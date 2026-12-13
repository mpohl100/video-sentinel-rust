use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use reqwest::Url;
use webrtc::api::APIBuilder;
use webrtc::api::media_engine::MediaEngine;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::rtp_transceiver::rtp_codec::RTPCodecType;
use webrtc::rtp_transceiver::rtp_codec::{RTCRtpCodecCapability, RTCRtpCodecParameters};
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc_media::Sample;

const ICE_GATHERING_TIMEOUT: Duration = Duration::from_secs(30);

pub struct WhipSession {
    pub track: Arc<TrackLocalStaticSample>,
    peer: Arc<RTCPeerConnection>,
    client: reqwest::Client,
    resource: Url,
}

impl WhipSession {
    pub async fn connect(
        whip_url: Url,
        session_id: &str,
        ice_server_urls: &[String],
        turn_username: &str,
        turn_credential: &str,
    ) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| format!("failed to create WHIP HTTP client: {error}"))?;

        let mut media_engine = MediaEngine::default();
        media_engine
            .register_codec(
                RTCRtpCodecParameters {
                    capability: RTCRtpCodecCapability {
                        mime_type: "video/H264".to_owned(),
                        clock_rate: 90_000,
                        sdp_fmtp_line:
                            "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42001f"
                                .to_owned(),
                        ..Default::default()
                    },
                    payload_type: 102,
                    ..Default::default()
                },
                RTPCodecType::Video,
            )
            .map_err(|error| format!("failed to register H.264 WebRTC codec: {error}"))?;

        let ice_servers = if ice_server_urls.is_empty() {
            Vec::new()
        } else {
            vec![RTCIceServer {
                urls: ice_server_urls.to_vec(),
                username: turn_username.to_owned(),
                credential: turn_credential.to_owned(),
                ..RTCIceServer::default()
            }]
        };
        let api = APIBuilder::new().with_media_engine(media_engine).build();
        let peer = Arc::new(
            api.new_peer_connection(RTCConfiguration {
                ice_servers,
                ..RTCConfiguration::default()
            })
            .await
            .map_err(|error| format!("failed to create WebRTC peer connection: {error}"))?,
        );
        let track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: "video/H264".to_owned(),
                clock_rate: 90_000,
                sdp_fmtp_line:
                    "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42001f"
                        .to_owned(),
                ..Default::default()
            },
            "video".to_owned(),
            session_id.to_owned(),
        ));
        if let Err(error) = peer.add_track(track.clone()).await {
            let _ = peer.close().await;
            return Err(format!("failed to add outgoing H.264 track: {error}"));
        }

        let offer = peer
            .create_offer(None)
            .await
            .map_err(|error| format!("failed to create WHIP offer: {error}"))?;
        let mut gathering_complete = peer.gathering_complete_promise().await;
        peer.set_local_description(offer)
            .await
            .map_err(|error| format!("failed to set local WHIP description: {error}"))?;
        tokio::time::timeout(ICE_GATHERING_TIMEOUT, gathering_complete.recv())
            .await
            .map_err(|_| "timed out gathering ICE candidates for WHIP".to_owned())?;

        let local_description = peer
            .local_description()
            .await
            .ok_or_else(|| "local WHIP description is unavailable".to_owned())?;
        let response = client
            .post(whip_url.clone())
            .header(reqwest::header::CONTENT_TYPE, "application/sdp")
            .header(reqwest::header::ACCEPT, "application/sdp")
            .body(local_description.sdp)
            .send()
            .await
            .map_err(|error| format!("WHIP signaling request failed: {error}"))?;
        if !response.status().is_success() {
            let status = response.status();
            let _ = peer.close().await;
            return Err(format!("WHIP endpoint returned HTTP {status}"));
        }

        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .ok_or_else(|| "WHIP response did not include a session Location".to_owned())?
            .to_str()
            .map_err(|_| "WHIP response contained an invalid session Location".to_owned())?;
        let resource = whip_url
            .join(location)
            .map_err(|error| format!("invalid WHIP session Location: {error}"))?;
        let answer_sdp = response
            .text()
            .await
            .map_err(|error| format!("failed to read WHIP SDP answer: {error}"))?;
        let answer = RTCSessionDescription::answer(answer_sdp)
            .map_err(|error| format!("WHIP endpoint returned invalid SDP: {error}"))?;
        if let Err(error) = peer.set_remote_description(answer).await {
            let _ = peer.close().await;
            return Err(format!("failed to set remote WHIP description: {error}"));
        }

        Ok(Self {
            track,
            peer,
            client,
            resource,
        })
    }

    pub async fn write_sample(
        track: &TrackLocalStaticSample,
        data: Vec<u8>,
        duration: Duration,
    ) -> Result<(), String> {
        track
            .write_sample(&Sample {
                data: Bytes::from(data),
                timestamp: std::time::SystemTime::now(),
                duration,
                ..Sample::default()
            })
            .await
            .map_err(|error| format!("failed to publish WHIP video frame: {error}"))
    }

    pub async fn close(self) -> Result<(), String> {
        let close_result = self
            .peer
            .close()
            .await
            .map_err(|error| format!("failed to close WebRTC peer: {error}"));
        let delete_result = self
            .client
            .delete(self.resource)
            .send()
            .await
            .map_err(|error| format!("failed to delete WHIP session: {error}"))?
            .error_for_status()
            .map_err(|error| format!("WHIP session deletion failed: {error}"));
        close_result?;
        delete_result?;
        Ok(())
    }
}
