use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use openh264::decoder::Decoder;
use openh264::formats::YUVSource;
use rtp::packetizer::Depacketizer;
use tokio::sync::{Mutex, mpsc, watch};
use tokio::time::{sleep, timeout};
use vs_core::slices::WrappedRgbImage;
use vs_service::service::{GetRectanglesResult, Service};
use webrtc::api::APIBuilder;
use webrtc::api::media_engine::MediaEngine;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::rtp::codecs::h264::H264Packet;
use webrtc::rtp_transceiver::rtp_codec::RTPCodecType;
use webrtc::rtp_transceiver::rtp_codec::{RTCRtpCodecCapability, RTCRtpCodecParameters};
use webrtc::rtp_transceiver::rtp_transceiver_direction::RTCRtpTransceiverDirection;
use webrtc::rtp_transceiver::{RTCPFeedback, RTCRtpTransceiverInit};
use webrtc::track::track_remote::TrackRemote;

use crate::frame_publisher::{FrameResult, FrameResultPublisher};

const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const ICE_GATHERING_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ACCESS_UNIT_BYTES: usize = 16 * 1024 * 1024;
const RTP_TIMESTAMP_MODULUS: u64 = 1_u64 << 32;

enum ReceiverError {
    Retryable(String),
    Fatal(String),
}

pub async fn run_forever(
    whep_url: reqwest::Url,
    ice_server_urls: Vec<String>,
    turn_username: String,
    turn_credential: String,
    service: Arc<Mutex<Service>>,
    publisher: FrameResultPublisher,
    session_id: String,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| format!("failed to create WHEP HTTP client: {error}"))?;
    let ice_servers = ice_servers(ice_server_urls, turn_username, turn_credential);
    let mut retry_delay = INITIAL_RETRY_DELAY;

    loop {
        match run_session(
            &client,
            &whep_url,
            &ice_servers,
            Arc::clone(&service),
            publisher.clone(),
            session_id.clone(),
        )
        .await
        {
            Ok(()) => eprintln!("WHEP stream ended; reconnecting after {retry_delay:?}"),
            Err(ReceiverError::Retryable(error)) => {
                eprintln!("WHEP connection failed: {error}; retrying after {retry_delay:?}");
            }
            Err(ReceiverError::Fatal(error)) => return Err(error),
        }

        sleep(retry_delay).await;
        retry_delay = retry_delay.saturating_mul(2).min(MAX_RETRY_DELAY);
    }
}

fn ice_servers(urls: Vec<String>, username: String, credential: String) -> Vec<RTCIceServer> {
    if urls.is_empty() {
        return Vec::new();
    }
    vec![RTCIceServer {
        urls,
        username,
        credential,
        ..RTCIceServer::default()
    }]
}

async fn run_session(
    client: &reqwest::Client,
    whep_url: &reqwest::Url,
    ice_servers: &[RTCIceServer],
    service: Arc<Mutex<Service>>,
    publisher: FrameResultPublisher,
    session_id: String,
) -> Result<(), ReceiverError> {
    let mut media_engine = MediaEngine::default();
    media_engine
        .register_codec(
            RTCRtpCodecParameters {
                capability: RTCRtpCodecCapability {
                    mime_type: webrtc::api::media_engine::MIME_TYPE_H264.to_owned(),
                    clock_rate: 90_000,
                    sdp_fmtp_line:
                        "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42001f"
                            .to_owned(),
                    rtcp_feedback: vec![
                        RTCPFeedback {
                            typ: "goog-remb".to_owned(),
                            parameter: String::new(),
                        },
                        RTCPFeedback {
                            typ: "ccm".to_owned(),
                            parameter: "fir".to_owned(),
                        },
                        RTCPFeedback {
                            typ: "nack".to_owned(),
                            parameter: String::new(),
                        },
                        RTCPFeedback {
                            typ: "nack".to_owned(),
                            parameter: "pli".to_owned(),
                        },
                    ],
                    ..Default::default()
                },
                payload_type: 102,
                ..Default::default()
            },
            RTPCodecType::Video,
        )
        .map_err(|error| {
            ReceiverError::Fatal(format!("failed to register H.264 WebRTC codec: {error}"))
        })?;

    let api = APIBuilder::new().with_media_engine(media_engine).build();
    let peer = Arc::new(
        api.new_peer_connection(RTCConfiguration {
            ice_servers: ice_servers.to_vec(),
            ..RTCConfiguration::default()
        })
        .await
        .map_err(|error| {
            ReceiverError::Retryable(format!("failed to create WebRTC peer connection: {error}"))
        })?,
    );

    let (state_sender, mut state_receiver) = watch::channel(RTCPeerConnectionState::New);
    peer.on_peer_connection_state_change(Box::new(move |state| {
        state_sender.send_replace(state);
        Box::pin(async {})
    }));

    let (track_error_sender, mut track_error_receiver) = mpsc::unbounded_channel();
    let track_service = Arc::clone(&service);
    let track_publisher = publisher.clone();
    let track_session_id = session_id.clone();
    peer.on_track(Box::new(move |track, _, _| {
        let track_service = Arc::clone(&track_service);
        let track_publisher = track_publisher.clone();
        let track_session_id = track_session_id.clone();
        let track_error_sender = track_error_sender.clone();
        Box::pin(async move {
            tokio::spawn(async move {
                if let Err(error) =
                    process_remote_track(track, track_service, track_publisher, track_session_id)
                        .await
                {
                    let _ = track_error_sender.send(error);
                }
            });
        })
    }));

    if let Err(error) = peer
        .add_transceiver_from_kind(
            RTPCodecType::Video,
            Some(RTCRtpTransceiverInit {
                direction: RTCRtpTransceiverDirection::Recvonly,
                send_encodings: Vec::new(),
            }),
        )
        .await
    {
        let _ = peer.close().await;
        return Err(ReceiverError::Fatal(format!(
            "failed to add receive-only video transceiver: {error}"
        )));
    }

    let resource = match perform_whep_handshake(client, whep_url, &peer).await {
        Ok(resource) => resource,
        Err(error) => {
            let _ = peer.close().await;
            return Err(ReceiverError::Retryable(error));
        }
    };

    let session_result = loop {
        tokio::select! {
            changed = state_receiver.changed() => {
                if changed.is_err() {
                    break Err(ReceiverError::Retryable(
                        "WebRTC peer state channel closed".to_owned()
                    ));
                }
                match *state_receiver.borrow() {
                    RTCPeerConnectionState::Disconnected
                    | RTCPeerConnectionState::Failed
                    | RTCPeerConnectionState::Closed => {
                        break Err(ReceiverError::Retryable(format!(
                            "WebRTC peer entered state {:?}",
                            *state_receiver.borrow()
                        )));
                    }
                    _ => {}
                }
            }
            Some(error) = track_error_receiver.recv() => break Err(error),
        }
    };

    if let Err(error) = peer.close().await {
        eprintln!("failed to close WebRTC peer connection: {error}");
    }
    if client.delete(resource).send().await.is_err() {
        eprintln!("failed to delete WHEP session resource");
    }

    session_result
}

async fn perform_whep_handshake(
    client: &reqwest::Client,
    whep_url: &reqwest::Url,
    peer: &RTCPeerConnection,
) -> Result<reqwest::Url, String> {
    let offer = peer
        .create_offer(None)
        .await
        .map_err(|error| format!("failed to create WebRTC offer: {error}"))?;
    let mut gathering_complete = peer.gathering_complete_promise().await;
    peer.set_local_description(offer)
        .await
        .map_err(|error| format!("failed to set local WebRTC description: {error}"))?;
    timeout(ICE_GATHERING_TIMEOUT, gathering_complete.recv())
        .await
        .map_err(|_| "timed out gathering ICE candidates".to_owned())?;

    let local_description = peer
        .local_description()
        .await
        .ok_or_else(|| "WebRTC local description is unavailable".to_owned())?;
    let response = client
        .post(whep_url.clone())
        .header(reqwest::header::CONTENT_TYPE, "application/sdp")
        .header(reqwest::header::ACCEPT, "application/sdp")
        .body(local_description.sdp)
        .send()
        .await
        .map_err(|_| "WHEP signaling request failed".to_owned())?;

    if !response.status().is_success() {
        return Err(format!("WHEP endpoint returned HTTP {}", response.status()));
    }

    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .ok_or_else(|| "WHEP response did not include a session Location".to_owned())?
        .to_str()
        .map_err(|_| "WHEP response contained an invalid session Location".to_owned())?;
    let resource = whep_url
        .join(location)
        .map_err(|error| format!("invalid WHEP session Location: {error}"))?;
    let answer_sdp = response
        .text()
        .await
        .map_err(|_| "failed to read WHEP SDP answer".to_owned())?;
    let answer = RTCSessionDescription::answer(answer_sdp)
        .map_err(|error| format!("WHEP endpoint returned invalid SDP: {error}"))?;
    peer.set_remote_description(answer)
        .await
        .map_err(|error| format!("failed to set remote WebRTC description: {error}"))?;

    Ok(resource)
}

async fn process_remote_track(
    track: Arc<TrackRemote>,
    service: Arc<Mutex<Service>>,
    publisher: FrameResultPublisher,
    session_id: String,
) -> Result<(), ReceiverError> {
    let codec = track.codec();
    if !codec
        .capability
        .mime_type
        .eq_ignore_ascii_case("video/h264")
    {
        return Err(ReceiverError::Fatal(format!(
            "unsupported negotiated video codec {}; this executable currently decodes H.264 only",
            codec.capability.mime_type
        )));
    }
    if codec.capability.clock_rate == 0 {
        return Err(ReceiverError::Fatal(
            "negotiated H.264 codec has an invalid zero clock rate".to_owned(),
        ));
    }

    let mut decoder = Decoder::new().map_err(|error| {
        ReceiverError::Fatal(format!("failed to initialize H.264 decoder: {error}"))
    })?;
    let mut assembler = H264FrameAssembler::new(codec.capability.clock_rate);

    loop {
        let (packet, _) = track.read_rtp().await.map_err(|error| {
            ReceiverError::Retryable(format!("remote WebRTC video track ended: {error}"))
        })?;
        let Some((frame_timestamp_ms, access_unit)) = assembler.push(&packet) else {
            continue;
        };
        if access_unit.is_empty() {
            continue;
        }

        let mut decoded_image = None;
        for nal_unit in openh264::nal_units(&access_unit) {
            let decoded_picture = decoder.decode(nal_unit).map_err(|error| {
                ReceiverError::Retryable(format!("failed to decode H.264 frame: {error}"))
            })?;
            if let Some(yuv) = decoded_picture {
                let (width, height) = yuv.dimensions();
                let mut rgb_data = vec![0; yuv.rgb8_len()];
                yuv.write_rgb8(&mut rgb_data);
                let width = u32::try_from(width).map_err(|error| {
                    ReceiverError::Fatal(format!("decoded frame width is out of range: {error}"))
                })?;
                let height = u32::try_from(height).map_err(|error| {
                    ReceiverError::Fatal(format!("decoded frame height is out of range: {error}"))
                })?;
                decoded_image = Some(
                    WrappedRgbImage::from_rgb_data(width, height, &rgb_data).map_err(|error| {
                        ReceiverError::Fatal(format!(
                            "failed to wrap decoded H.264 frame as RGB: {error}"
                        ))
                    })?,
                );
            }
        }

        if let Some(image) = decoded_image {
            let request = service
                .lock()
                .await
                .get_rectangles_request(&session_id)
                .ok_or_else(|| {
                    ReceiverError::Fatal(format!("configured session {session_id} was not found"))
                })?;
            let frame_image = image.clone();
            let result = request.get_rectangles_with(|| Ok(frame_image)).await;
            let frame_result = match result {
                GetRectanglesResult::Success(frame_result) => frame_result,
                GetRectanglesResult::SessionNotFound => {
                    return Err(ReceiverError::Fatal(format!(
                        "configured session {session_id} was not found"
                    )));
                }
                GetRectanglesResult::ComputationFailed(error) => {
                    return Err(ReceiverError::Fatal(format!(
                        "rectangle calculation failed: {error}"
                    )));
                }
            };
            publisher
                .publish(FrameResult {
                    session_id: session_id.clone(),
                    frame_timestamp_ms,
                    image,
                    mosaics: frame_result.mosaics,
                    complete_image_ascii: frame_result.complete_image_ascii,
                })
                .await
                .map_err(ReceiverError::Fatal)?;
        }
    }
}

struct H264FrameAssembler {
    depacketizer: H264Packet,
    clock: RtpTimestampClock,
    current_timestamp: Option<u32>,
    frame_timestamp_ms: i64,
    access_unit: BytesMut,
}

impl H264FrameAssembler {
    fn new(clock_rate: u32) -> Self {
        Self {
            depacketizer: H264Packet::default(),
            clock: RtpTimestampClock::new(clock_rate),
            current_timestamp: None,
            frame_timestamp_ms: 0,
            access_unit: BytesMut::new(),
        }
    }

    fn push(&mut self, packet: &rtp::packet::Packet) -> Option<(i64, Bytes)> {
        let timestamp = packet.header.timestamp;
        if self.current_timestamp != Some(timestamp) {
            self.current_timestamp = Some(timestamp);
            self.access_unit.clear();
            self.depacketizer = H264Packet::default();
            self.frame_timestamp_ms = match self.clock.timestamp_ms(timestamp) {
                Ok(timestamp_ms) => timestamp_ms,
                Err(error) => {
                    eprintln!("{error}");
                    return None;
                }
            };
        }

        let payload = match self.depacketizer.depacketize(&packet.payload) {
            Ok(payload) => payload,
            Err(error) => {
                self.access_unit.clear();
                self.current_timestamp = None;
                eprintln!("dropping invalid H.264 RTP payload: {error}");
                return None;
            }
        };
        if self.access_unit.len().saturating_add(payload.len()) > MAX_ACCESS_UNIT_BYTES {
            self.access_unit.clear();
            self.current_timestamp = None;
            eprintln!("dropping H.264 access unit exceeding the 16 MiB limit");
            return None;
        }
        self.access_unit.extend_from_slice(&payload);

        if packet.header.marker {
            let access_unit = std::mem::take(&mut self.access_unit).freeze();
            self.current_timestamp = None;
            return Some((self.frame_timestamp_ms, access_unit));
        }
        None
    }
}

struct RtpTimestampClock {
    clock_rate: u32,
    origin: Option<u64>,
    last_timestamp: Option<u32>,
    wrap_count: u64,
}

impl RtpTimestampClock {
    fn new(clock_rate: u32) -> Self {
        Self {
            clock_rate,
            origin: None,
            last_timestamp: None,
            wrap_count: 0,
        }
    }

    fn timestamp_ms(&mut self, timestamp: u32) -> Result<i64, String> {
        let previous_timestamp = self.last_timestamp;
        let mut packet_wrap_count = self.wrap_count;
        match previous_timestamp {
            Some(previous) if timestamp < previous && previous - timestamp > u32::MAX / 2 => {
                self.wrap_count = self.wrap_count.saturating_add(1);
                self.last_timestamp = Some(timestamp);
                packet_wrap_count = self.wrap_count;
            }
            Some(previous) if timestamp > previous && timestamp - previous > u32::MAX / 2 => {
                packet_wrap_count = self.wrap_count.saturating_sub(1);
            }
            Some(previous) if timestamp >= previous => {
                self.last_timestamp = Some(timestamp);
            }
            None => self.last_timestamp = Some(timestamp),
            Some(_) => {}
        }

        let extended = packet_wrap_count
            .saturating_mul(RTP_TIMESTAMP_MODULUS)
            .saturating_add(u64::from(timestamp));
        let origin = *self.origin.get_or_insert(extended);
        let elapsed = extended.saturating_sub(origin);
        let millis = elapsed
            .checked_mul(1_000)
            .ok_or_else(|| "RTP timestamp exceeds millisecond range".to_owned())?
            / u64::from(self.clock_rate);
        i64::try_from(millis).map_err(|error| format!("RTP timestamp is out of range: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::{H264FrameAssembler, RtpTimestampClock};
    use bytes::Bytes;
    use rtp::packet::Packet;

    #[test]
    fn converts_rtp_ticks_to_stream_relative_milliseconds_across_wrap() {
        let mut clock = RtpTimestampClock::new(90_000);
        assert_eq!(clock.timestamp_ms(u32::MAX - 89_999).unwrap(), 0);
        assert_eq!(clock.timestamp_ms(0).unwrap(), 1_000);
    }

    #[test]
    fn h264_assembler_keeps_timestamp_with_the_complete_access_unit() {
        let mut assembler = H264FrameAssembler::new(90_000);
        let mut first = Packet::default();
        first.header.timestamp = 90_000;
        first.payload = Bytes::from_static(&[0x65, 0x11, 0x22]);
        assert!(assembler.push(&first).is_none());

        let mut last = Packet::default();
        last.header.timestamp = 90_000;
        last.header.marker = true;
        last.payload = Bytes::from_static(&[0x61, 0x33, 0x44]);
        let (timestamp_ms, access_unit) = assembler.push(&last).unwrap();
        assert_eq!(timestamp_ms, 0);
        assert_eq!(
            access_unit.as_ref(),
            &[0, 0, 0, 1, 0x65, 0x11, 0x22, 0, 0, 0, 1, 0x61, 0x33, 0x44]
        );
    }
}
