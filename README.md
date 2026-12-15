# Video Sentinel

**Tags:** `rust` `computer-vision` `image-processing` `graphql` `ros2` `video`

## Introduction

Video Sentinel finds image regions with similar shapes and can track them across
frames or detect configured reference objects. The Rust workspace contains the
image-processing and detection pipeline, a reusable service layer, a GraphQL
service, a ROS 2 node, and a command-line video processor.

The workspace uses Rust 2024. Build the workspace with:

```sh
cargo build --release --workspace
```

The applications are:

- `video-sentinel-service`: HTTPS GraphQL API, bound to `127.0.0.1` by default.
- `video-sentinel-ros2-node`: subscribes to compressed ROS 2 images and
  publishes `vision_msgs/Detection2DArray`.
- `video-sentinel-exe`: processes a video or still image, writing annotations
  or streaming enriched rectangle results as JSON Lines.
- `video-sentinel-webrtc-exe`: receives an H.264 WHEP stream, processes one
  YAML-configured RGB session, and publishes frame results over GraphQL
  subscriptions or RabbitMQ.
- `video-sentinel-studio`: discovers webcams, app windows, and displays;
  republishes throttled previews through WHIP/WebRTC or rolling PNG files.

## Usage: GraphQL

Start the API from the workspace root:

```sh
cargo run --release -p video-sentinel-service -- --port 8080
```

The GraphQL endpoint is `https://localhost:8080/graphql`; the server generates
a self-signed localhost certificate at startup. Use `curl -k` only for local
development, or configure a trusted certificate before exposing the service.
The browser GraphQL Playground is available at the same URL.

Create a session by sending one of these GraphQL mutations. Each session ID must
be unique. `results` can be `ABSOLUTE` or `RELATIVE`.

**Ordinary session** — segments each frame into mosaics without temporal
tracking:

```graphql
mutation {
  createOrdinarySession(
    sessionId: "ordinary-1"
    basicParams: { doGrayscale: true, gradientThreshold: 15, minArea: 0.0 }
    results: ABSOLUTE
  )
}
```

Optionally add RGB filters to an ordinary or object session:

```graphql
mutation {
  addColorFilter(
    sessionId: "ordinary-1"
    color: { red: 255, green: 0, blue: 0 }
    thresholdForColor: { red: 20, green: 10, blue: 10 }
  )
}
```

Each threshold is an inclusive absolute tolerance in the 0–255 channel range,
compared against the mosaic's rounded average RGB color. A mosaic passes if all
three channels match any one filter. Multiple calls add alternatives; without
filters, all mosaics are returned. Each request captures the configuration when
it is created; requests joining an active calculation share its configuration.
ROS 2 ordinary and object sessions accept the equivalent `session.color_filters`
list; see the commented examples in their YAML files. Avoid adding too many
filters: each additional filter can slow down the algorithm.

**Eye session** — tracks matching mosaics from frame to frame:

```graphql
mutation {
  createEyeSession(
    sessionId: "eye-1"
    basicParams: { doGrayscale: true, gradientThreshold: 15, minArea: 0.0 }
    eyeParams: {
      tileParams: { tileX: 0.1, tileY: 0.1 }
      bucketDelta: 0.05
      traceParams: { numSkeleton: 18 }
      targetSimilarity: 0.7
      doAdjustSimilarity: true
    }
    results: ABSOLUTE
  )
}
```

**Object session** — finds configured reference objects. Create the session,
optionally add color filters with `addColorFilter`, then add references:

```graphql
mutation {
  createObjectSession(
    sessionId: "object-1"
    basicParams: { doGrayscale: true, gradientThreshold: 15, minArea: 0.0 }
    objectDetectionParams: {
      tileParams: { tileX: 0.1, tileY: 0.1 }
      bucketDelta: 0.05
      traceParams: { numSkeleton: 18 }
      targetSimilarity: 0.7
      doAdjustSimilarity: true
    }
    results: ABSOLUTE
  )
}
```

For object sessions, filters select mosaics both when a reference is added and
when frame candidates are matched. Add filters before adding references: later
filters do not rebuild existing references. If no reference mosaics pass, adding
the reference fails. ASCII-art references are black and white, so their filters
must allow the relevant grayscale colors. With no filters, all mosaics remain
eligible. ROS 2 loads object-session filters before its references.

```graphql
mutation {
  addObjectToBeDetectedAsAsciiArt(
    sessionId: "object-1"
    objectId: "target"
    asciiArt: """
      ..##..
      .####.
      ######
      .####.
      ..##..
    """
  )
}
```

To process an image, call `getRectangles` with a JPEG file using the GraphQL
multipart upload convention:

```sh
curl -k https://localhost:8080/graphql \
  -F 'operations={"query":"mutation ($sessionId: String!, $image: Upload!) { getRectangles(sessionId: $sessionId, image: $image) { label color area boundingBox { topLeft { x y } bottomRight { x y } } } }","variables":{"sessionId":"eye-1","image":null}}' \
  -F 'map={"0":["variables.image"]}' \
  -F '0=@frame.jpg;type=image/jpeg'
```

The result includes each detected region's bounding box, color, area, and other
geometry and image statistics. Use `getOrdinarySession`, `getEyeSession`, or
`getObjectSession` to retrieve session state; the corresponding query takes a
`sessionId`. For example:

### WebRTC frame-result subscriptions

The WHEP executable receives an H.264 video stream and loads exactly one
ordinary, eye, or object RGB session from YAML. By default, it hosts its own
GraphQL API and publishes frame results to GraphQL subscriptions. Start it with
the stream's WHEP receiver URL and a session config:

```sh
cargo run --release -p video-sentinel-webrtc-exe -- \
  --whep-url 'https://media.example/whep/camera-1' \
  --config apps/video-sentinel-webrtc-exe/config/session.example.yaml \
  --graphql-port 8081 \
  --ice-server 'stun:stun.example:3478'
```

For TURN, supply an ICE server URL and both `--turn-username` and
`--turn-credential`. The executable retries stream failures with bounded
exponential backoff. It currently negotiates H.264 constrained-baseline (`profile-level-id=42001f`,
packetization-mode 1) only; streams negotiating another profile or video codec
fail explicitly. Reference image paths in object-session
YAML are relative to the YAML file.

### Webcam, app-window, and desktop capture

`video-sentinel-studio` discovers webcams, app windows, and displays and
exposes a loopback-only GraphQL control API at
`http://127.0.0.1:8082/graphql`. Webcam indexes 0–7 are probed by default;
raise `--camera-index-limit` (maximum 256) if the host has more devices.
`--platform auto` (OpenCV backend selection) or `linux`, `windows`, or `macos`
selects the webcam backend:

```sh
cargo run --release -p video-sentinel-studio -- \
  --platform auto \
  --output-mode graphql-subscription
```

Studio can send PNG preview frames to an LLM. Configure it on startup with
`--llm-provider` and `--llm-model`; use `--llm-api-key` or the provider's
standard environment variable for credentials. You can also set
`VIDEO_SENTINEL_STUDIO_LLM_API_KEY` as a shared fallback for providers without
a provider-specific environment variable. Explicit `--llm-api-key` or
GraphQL `apiKey` values take precedence over environment variables; a
provider-specific variable takes precedence over the shared fallback.
Environment variables supply credentials only and do not select a provider or
model. `--llm-base-url` is available
for OpenAI-compatible and Responses API servers, Ollama, DeepSeek, Cerebras,
Hugging Face, and OpenRouter. For example:

```sh
OPENAI_API_KEY='YOUR_API_KEY' cargo run --release -p video-sentinel-studio -- \
  --llm-provider openai \
  --llm-model gpt-4o-mini
```

Provider values are `openai`, `anthropic`, `gemini`, `deepseek`, `cerebras`,
`hugging-face`, `openrouter`, `ollama`, `mistralrs`, `apple-fm`,
`openai-compatible`, and `responses-api`. The generic OpenAI-compatible
provider requires `--llm-base-url`; the generic Responses API provider requires
both `--llm-base-url` and an API key. Ollama uses `OLLAMA_HOST` or
`http://localhost:11434` by default. MistralRS loads its selected multimodal
model when configured. Apple Foundation Models requires a supported Apple
platform.
The selected model must accept image inputs.
Provider environment variables are `OPENAI_API_KEY`, `CLAUDE_API_KEY`,
`GEMINI_API_KEY`, `DEEPSEEK_API_KEY`, `CEREBRAS_API_KEY`, `HF_TOKEN`, and
`OPENROUTER_API_KEY`, respectively. `VIDEO_SENTINEL_STUDIO_LLM_API_KEY` can
provide a key for generic OpenAI-compatible or Responses API endpoints (and
other providers that accept an API key). Local providers that do not use API
keys, such as MistralRS and Apple Foundation Models, do not consume it.

The global configuration can also be set or cleared through GraphQL and applies
to all active and future `PNG_FILE` sessions. `llmConfig` returns only the
provider and model; it never returns the API key:

```graphql
mutation {
  configureLlm(config: {
    provider: OPENAI
    model: "gpt-4o-mini"
    apiKey: "YOUR_API_KEY"
  }) {
    configured
    provider
    model
  }
}
```

Use `configureLlm(config: null)` to clear it. An in-flight request continues
with the configuration it started with.

For PNG capture sessions, `CamSession` and `WebcamPreviewSettings` accept
`changedAreaThresholdPercentage`, defaulting to `0.0` and limited to `0`–`100`.
Studio configures a `vs-service` eye session per capture session using its
default parameters except for a blur size of `3`. It sums the areas of all
non-blue bounding boxes and divides by the PNG's pixel area. The prompt and PNG
are sent only when that percentage is strictly greater than the configured
threshold; at the default, any detected change can trigger an LLM request.
Below-threshold frames for sessions with a prompt and configured LLM are
published through `nothingChanged`, which includes session, source, kind, frame,
and capture-time metadata. Changed frames are still dropped while that
session's previous LLM request is in flight.

```graphql
subscription {
  nothingChanged(sessionId: "desktop-session") {
    sessionId
    sourceUuid
    kind
    frameIndex
    capturedAtMs
  }
}
```

Pass `--auto-stream` to automatically create local PNG preview sessions for
all discovered webcams, app windows, and displays, including sources added
later. Each session uses 1 fps, 320 px width, and one retained file. Source
changes reconnect the session and source removal stops it; its auto-stream
preview directory is removed when Studio disconnects that session. A failed source is
logged and retried with bounded backoff without stopping other sources. The
option is off by default; automatic sessions appear in `captureSessions` with
IDs of the form `auto-stream-<source UUID>`, and `autoStreamEnabled` reports
whether the option is active. Automatic capture can include
private windows and webcams, even when their previews are not inspected.
An abrupt Studio process stop can leave preview files in `--preview-directory`;
choose and manage that directory accordingly.

OpenCV must be built with the selected camera backend enabled. Camera and
screen-capture permissions are controlled by the operating system.
`--ice-server` accepts STUN/TURN URLs for WebRTC connectivity; TURN credentials
are supplied with both `--turn-username` and `--turn-credential`.

The [opencv crate](https://crates.io/crates/opencv) provides the shared
`VideoCapture` API used here. The [nokhwa crate](https://docs.rs/nokhwa/latest/nokhwa/)
is another cross-platform option with native V4L2, Media Foundation, and
AVFoundation capture plus device queries; its OpenCV backend does not document
device enumeration. Studio keeps OpenCV for frame capture as requested and
uses the selected backend (`--platform`) for device probing. The
[XCap 0.10.1](https://crates.io/crates/xcap/0.10.1) enumerates monitors and
windows and captures frames on Windows, macOS, and Linux/X11. Studio polls individual
screenshots at each session's configured preview rate, so its frame throttling
and PNG retention settings apply to screen sources as they do to webcams.
Studio enables XCap's `wgc` feature. On Windows this uses Windows Graphics
Capture for window and monitor frames instead of XCap's default GDI
`PrintWindow`/`BitBlt` window-capture path, which can return blank pixels for
GPU-rendered applications. This captures the selected window directly without
bringing it to the foreground, but does not guarantee frames for minimized
windows, protected content, or windows on another virtual desktop.
On macOS, XCap currently captures individual windows through
`CGWindowListCreateImage`; Screen Recording permission is controlled by macOS.
On Linux/X11, XCap captures window drawables directly, with results depending on
the X server and window state. Wayland's ScreenCast portal can request a
user-selected window and provide a PipeWire stream, but Studio does not yet
bind that interactive selection to its discovered window UUIDs.
Linux builds need the system development libraries required by XCap, including
Wayland, EGL, PipeWire, and GBM development packages.

The `captureSources` query and `sourceDiscovery` subscription provide compact
`{ uuid, kind, label }` records. Source UUIDs are opaque and stable while the
source remains discoverable in the current Studio process; query sources again
after a restart. Events use `ADDED`, `REMOVED`, or `UPDATED`, for example:

```json
{"change":"ADDED","source":{"uuid":"a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11","kind":"APP","label":"Firefox: Work dashboard"}}
```

`captureSourceStatuses` reports whether each kind's discovery backend is
supported and any enumeration limitation. The JSON Lines and RabbitMQ
transports publish the same source events; RabbitMQ defaults to exchange
`video-sentinel.capture-source-discovery` and routing key
`capture.source.discovery`. Select transports with `--output-mode console-out`
or `--output-mode rabbitmq --rabbitmq-uri 'amqp://...'`. `--output-mode` does
not select preview output. App labels include OS app names and window titles,
which may expose private document names, URLs, or message text to the selected
transport.

Use `connectSource` with the selected source's `kind`, `uuid`, and exact current
`label` inside `CamSession`. Refresh the label after an `UPDATED` event. The
existing FPS, width, `WEB_RTC`/`PNG_FILE`, and rolling file-retention settings
apply to each source:

```graphql
mutation {
  connectSource(
    sessionId: "work-window"
    session: {
      kind: APP
      uuid: "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"
      label: "Firefox: Work dashboard"
      prompt: "Summarize the visible page."
      numPreviewFramesPerSecond: 1
      previewFrameWidth: 320
      previewOutputMode: PNG_FILE
      previewNumRetainFiles: 4
    }
  ) {
    sessionId
    kind
    sourceUuid
    label
    active
  }
}
```

For WebRTC output, pass both WHIP and WHEP endpoints; the returned `whepUrl` is
the input for `video-sentinel-webrtc-exe --whep-url`. PNG frames are written
under `--preview-directory`. `previewFiles(sessionId: ...)` returns paths;
`previewArtifacts(sessionId: ...)` also includes the source UUID, kind, label,
frame index, and capture time so the skill can attribute each PNG. PNG output
supports 1–60 fps and widths 2–4096 px. WebRTC output is capped at 30 fps and
1280 px width and rejects frames above 1280×720, matching the receiver's
baseline H.264 profile. WebRTC widths must be even. `disconnectSource` stops
any capture session; `disconnectWebcam` remains as the webcam alias.

The legacy `connectWebcam(deviceId:..., session:...)` mutation remains
available with the original preview-settings fields through the
`WebcamPreviewSettings` input, as do `cameraDiscovery` and `previewFiles`.
`captureSessions` lists all running source sessions; `webcamSessions` remains
webcam-only.

`CamSession.prompt` (and `WebcamPreviewSettings.prompt` for
`connectWebcam`) is optional; omit it or pass an empty string to disable LLM
analysis for that session. For `PNG_FILE` sessions with a configured LLM and a
non-empty prompt, Studio sends the captured PNG bytes with that prompt. It
allows one request per session at a time: while a request is running, new
frames are still captured and saved as previews but are not queued or submitted.
Requests time out after five seconds, after which a later frame can be sent.
`WEB_RTC` sessions do not submit images to the LLM.

Subscribe to `llmResponses` to receive successful responses and request errors.
Events include the session, source, frame index, capture timestamp, and either
`response` or `error`; events are transient, so subscribe before expecting
results:

```graphql
subscription {
  llmResponses(sessionId: "work-window") {
    sessionId
    sourceUuid
    kind
    frameIndex
    capturedAtMs
    response
    error
  }
}
```

Subscribe to `studioFrames` for new frames from every active capture session
through one GraphQL subscription using
`ws://127.0.0.1:8082/graphql/ws`:

```graphql
subscription {
  studioFrames {
    sessionId
    sourceUuid
    kind
    frameIndex
    capturedAtMs
    previewPath
  }
}
```

The stream does not start sessions or replay existing frames. `frameIndex`
increases per session. `previewPath` is a local PNG path for `PNG_FILE` sessions
and is `null` for `WEB_RTC` sessions; retrieve WHEP connection details from
`captureSessions` for those streams. Copy PNGs promptly because configured file
retention can remove them after later frames. The frame stream has no
start/stop replay; query `captureSessions` for active state and `lastError`, and
use `sourceDiscovery` to detect source removal. Subscribing globally can expose
metadata for private windows and webcams; consumers should load only frames
relevant to the user's request.

Prompt-aware clients can publish initial status and meaningful transitions.
Subscribe before publishing; events are transient and are not replayed:

```graphql
subscription {
  monitorEvents(monitorId: "monitor-1") {
    eventId
    sessionId
    sourceUuid
    kind
    frameIndex
    capturedAtMs
    transition
    summary
  }
}
```

```graphql
mutation {
  publishPromptEvent(input: {
    monitorId: "monitor-1"
    sessionId: "auto-stream-a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"
    frameIndex: 12
    capturedAtMs: 1730000000000
    transition: INITIAL
    summary: "The requested page is visible"
  }) {
    eventId
    monitorId
    transition
    summary
  }
}
```

`transition` is `INITIAL` or `CHANGED`; `summary` must be 1–500 characters.
The mutation requires an active capture session and at least one active
`monitorEvents` subscriber. Studio relays events but does not interpret natural
language prompts. Automatic messages in a Copilot chat still require a host
event-delivery integration.

Screen capture is best-effort. XCap's Linux window/display enumeration is
X11-backed; its Wayland capture path does not guarantee visibility of every
native Wayland window or complete monitor enumeration. Inactive virtual
desktops/workspaces are not guaranteed on any OS. Studio reports limitations
in `captureSourceStatuses`, surfaces capture failures on the session, never
switches desktops automatically, and requires an explicit mutation to start
capturing a discovered source.

[scap 0.0.8](https://crates.io/crates/scap/0.0.8) was also evaluated. It
advertises native Windows Graphics Capture, ScreenCaptureKit, and PipeWire
backends, but its Linux `get_all_targets()`
currently returns no targets and its portal capture asks the user to select a
source interactively at capture time. That cannot reliably bind discovery
UUIDs to a chosen target, so Studio uses XCap for enumerated sources and
reports platform limitations rather than claiming that Scap provides
UUID-addressable discovery everywhere. The API binds only to loopback to avoid
exposing unauthenticated capture controls to the network.

The GraphQL API is available at `https://localhost:8081/graphql`; its
WebSocket subscription endpoint is `wss://localhost:8081/graphql/ws`. For local
development the HTTPS certificate is self-signed, as with
`video-sentinel-service`. Subscribe to one frame event at a time:

```graphql
subscription {
  frameResults(sessionId: "webrtc-eye") {
    sessionId
    frameTimestampMs
    mosaics {
      label
      area
      boundingBox {
        topLeft { x y }
        bottomRight { x y }
      }
    }
  }
}
```

`frameTimestampMs` is the stream-relative media timestamp derived from the
frame's RTP timestamp clock (the first received timestamp is zero); it is not
wall-clock time. Each event contains every enriched mosaic produced for that
single video frame.

### Console frame-result output

Select `--output console` to stream one JSON record per processed frame to
stdout, using the same camelCase envelope as
`video-sentinel-exe --output-mode stream`:

```sh
cargo run --release -p video-sentinel-webrtc-exe -- \
  --whep-url 'https://media.example/whep/camera-1' \
  --config apps/video-sentinel-webrtc-exe/config/session.example.yaml \
  --output console > frames.ndjson
```

Each line contains `frameIndex`, `timestampMs`, optional
`completeImageAscii`, and `mosaics`. The zero-based `frameIndex` increases
across WHEP reconnects for the lifetime of the executable. The timestamp is
the stream-relative RTP-clock timestamp; progress and errors are written to
stderr so stdout remains usable as newline-delimited JSON.

### Per-frame file output

Select `--output file-per-frame` to save resized PNGs of the original decoded
RGB frames, or `--output file-per-frame-with-json` to save each PNG with its
matching Console-format JSON frame record. Both modes require a positive
`--frame-width`, a positive rolling capacity in `--max-files`, and a
`--frame-output-filename` ending in `.png` with exactly one
`{frame_index}` placeholder. The PNG preserves aspect ratio; JSON files use
the same filename stem with a `.json` extension. The newest N frame outputs are
retained, with each PNG/JSON pair counting as one output. Frame indices remain
sequential across WHEP reconnects.

Select `--output directory-per-frame-with-mosaic-file` to create one directory
per frame. It requires the same positive `--frame-width` and `--max-files`
settings plus `--frame-output-directory` with exactly one `{frame_index}`
placeholder (for example, `frames/frame-{frame_index}`). Each directory
contains the resized source frame as `frame.png`, the Console-format frame
envelope as `frame.json`, and `mosaic-<uuid>.png` for every top-level and nested
sub-mosaic. Mosaic PNGs render the mosaic's ASCII art using its color map; this
mode enables mosaic ASCII generation while preserving the other session
settings in both `video-sentinel-exe` and `video-sentinel-webrtc-exe`. Pass
`--no-ascii` to skip ASCII generation instead: `frame.json`
retains mosaic metadata without ASCII art, and each mosaic PNG is rendered from
the source pixels inside its slice geometry, with a black background outside
the mosaic. In this mode, mosaic PNGs are downscaled so neither dimension
exceeds `--frame-width`. The full-frame PNG is always resized to that width.
`--max-files` counts whole frame directories, which are removed as a unit when
they roll out. Existing target directories are not overwritten.

The WHEP receiver runs continuously, so bound a capture externally. The
timeout exit status is expected when the requested capture period expires:

```sh
output_dir="$(mktemp -d /tmp/video-sentinel-webrtc-frames.XXXXXX)"
timeout --signal=TERM 30s cargo run --release -p video-sentinel-webrtc-exe -- \
  --whep-url 'https://media.example/whep/camera-1' \
  --config adapters/video-sentinel-webrtc-exe/config/session.example.yaml \
  --output file-per-frame-with-json \
  --frame-width 320 \
  --max-files 1000 \
  --frame-output-filename "$output_dir/frame-{frame_index}.png"
```

After capture, inspect the matching `.json` records for ASCII art and
timestamps and use their `.png` files for full-color frame previews. Size
`--max-files` to retain the desired portion of the capture, then remove the
temporary output directory.

To capture mosaic PNGs as well, use the directory output mode:

```sh
output_dir="$(mktemp -d /tmp/video-sentinel-webrtc-frames.XXXXXX)"
timeout --signal=TERM 30s cargo run --release -p video-sentinel-webrtc-exe -- \
  --whep-url 'https://media.example/whep/camera-1' \
  --config adapters/video-sentinel-webrtc-exe/config/session.example.yaml \
  --output directory-per-frame-with-mosaic-file \
  --frame-width 320 \
  --max-files 1000 \
  --frame-output-directory "$output_dir/frame-{frame_index}"
```

Each retained frame directory contains `frame.png`, `frame.json`, and PNGs for
all top-level and nested mosaics. ASCII generation is enabled for this mode.

### RabbitMQ frame-result publishing

Select RabbitMQ instead of GraphQL with `--output rabbitmq`. Supply the broker
URI using `RABBITMQ_URI` (recommended so credentials are not exposed in process
arguments) or `--rabbitmq-uri`:

```sh
export RABBITMQ_URI='amqp://user:password@localhost:5672/%2f'
cargo run --release -p video-sentinel-webrtc-exe -- \
  --whep-url 'https://media.example/whep/camera-1' \
  --config apps/video-sentinel-webrtc-exe/config/session.example.yaml \
  --output rabbitmq \
  --rabbitmq-exchange video-sentinel.frame-results \
  --rabbitmq-routing-key frame-results.webrtc-eye
```

RabbitMQ mode does not start the GraphQL server; WHEP remains the receive-only
video input. The publisher declares a durable topic exchange and publishes one
persistent JSON message per processed frame with publisher confirms. Consumers
declare durable queues and bind them to a routing key such as
`frame-results.webrtc-eye`; bind to `frame-results.*` to receive all
single-segment session keys, or `frame-results.#` to receive sessions whose IDs
contain periods as well.

The default routing key is `frame-results.<session-id>`; override it with
`--rabbitmq-routing-key` when consumers use a different binding convention.

Each message has this shape; `mosaics` contains the complete enriched result
list for exactly one frame (including an empty list when no mosaics were
detected):

```json
{
  "schemaVersion": 1,
  "messageId": "c1b02a7e-...",
  "sessionId": "webrtc-eye",
  "frameTimestampMs": 0,
  "mosaics": []
}
```

The timestamp has the same stream-relative RTP-clock semantics as the GraphQL
event. A bounded publisher queue absorbs short broker outages and applies
backpressure when full; an indefinite outage cannot be retained in memory.
Publish/connection errors are retried with bounded exponential delay, and
publisher confirms provide at-least-once delivery. A message may be delivered
more than once if a connection is lost before its confirm arrives; consumers
should deduplicate using `messageId`.

**3D triangle session** — create the session, then send an RGB JPEG and a tightly
packed raw depth buffer. The API accepts `UINT16_MM` (`16UC1`, little-endian by
default; zero is invalid) or `FLOAT32_M` (`32FC1`); `depthIsBigendian` selects
the upload byte order. Supply both cameras' raw-image intrinsics/distortion and
the depth-optical-to-RGB-optical rigid transform when creating the session:

```graphql
mutation CreateTriangleSession {
  createThreeDTriangleSession(
    sessionId: "triangles-1"
    depthCamera: {
      width: 640, height: 480, fx: 580, fy: 580, cx: 320, cy: 240
      distortionModel: "plumb_bob", distortion: [0, 0, 0, 0, 0]
    }
    rgbCamera: {
      width: 1280, height: 720, fx: 900, fy: 900, cx: 640, cy: 360
      distortionModel: "plumb_bob", distortion: [0, 0, 0, 0, 0]
    }
    depthToRgb: {
      translationX: 0.05, translationY: 0, translationZ: 0
      rotationX: 0, rotationY: 0, rotationZ: 0, rotationW: 1
    }
  )
}
```

For `getThreeDTriangles`, multipart uploads are variables `$rgb` (JPEG) and
`$depth` (raw sample bytes). Its other required arguments are `depthWidth`,
`depthHeight`, and `depthEncoding`. Camera calibration and transform are stored
on the session and need not be resubmitted for each frame. Each camera object
contains `width`, `height`, `fx`, `fy`, `cx`, `cy`, `distortionModel`, and
`distortion`; the transform contains `translationX/Y/Z` and quaternion
`rotationX/Y/Z/W`. The operation currently returns an empty list: depth
registration and validation are implemented, but triangle extraction is left
as a TODO.

```graphql
mutation GetTriangles($sessionId: String!, $rgb: Upload!, $depth: Upload!) {
  getThreeDTriangles(
    sessionId: $sessionId
    rgb: $rgb
    depth: $depth
    depthWidth: 640
    depthHeight: 480
    depthEncoding: UINT16_MM
  ) { vertexA { x y z } vertexB { x y z } vertexC { x y z } }
}
```

Native OpenCV `calib3d` undistortion and projection primitives perform depth
registration with separate input/output resolutions; the contrib `registerDepth`
routine is avoided. Calculations are serialized per session through a bounded
worker. Concurrent `getRectangles` or `getThreeDTriangles` calls join the
calculation already in progress, and their uploads are discarded without
decoding. The ROS 2 node keeps
receiving images while calculations run, discarding them without decoding or
publishing detections for them. The video-file processor awaits each frame's
result before advancing, so every frame is processed in order.

```graphql
query {
  getEyeSession(sessionId: "eye-1") {
    basicParams { doGrayscale gradientThreshold minArea }
    eyeParams {
      tileParams { tileX tileY }
      bucketDelta
      traceParams { numSkeleton }
      targetSimilarity
    }
    results
  }
}
```

For object references from an image instead, use
`addObjectToBeDetectedAsImage(sessionId:, objectId:, image:, surroundingRectangle:)`
with a JPEG upload and a rectangle containing `topLeft` and `bottomRight`
points.

## Usage: video-sentinel-exe

Choose exactly one input: `--input-video` or `--image-file`. Select an output
mode with `--output-mode`:

- `same` (the default) writes annotated media to `--output`. The input type
  determines whether the output is a video or image.
- `stream` writes newline-delimited JSON frame envelopes to stdout, without an
  output path. Stdout contains only JSON; progress and errors go to stderr.
- `files-per-frame` writes downscaled PNGs from the original decoded video
  frames, without rectangle overlays.
- `file-per-frame-with-json` writes those PNGs plus one JSON file per frame.
  Each JSON file contains the same envelope as one `stream` record.
- `directory-per-frame-with-mosaic-file` writes one directory per frame with a
  downscaled source PNG, the `stream`-format JSON envelope, and a PNG for every
  top-level and nested mosaic.

The two file-per-frame modes require `--frame-width`, `--max-files`, and
`--frame-output-filename`. Width preserves the source aspect ratio. The
filename must end in `.png` and contain exactly one `{frame_index}` placeholder,
for example `frames/frame-{frame_index}.png`; the paired JSON uses the same
stem with a `.json` extension. The directory mode uses the same width and
rolling capacity with `--frame-output-directory`, which must contain exactly
one `{frame_index}` placeholder, for example
`frames/frame-{frame_index}`. Each directory contains `frame.png`, `frame.json`,
and `mosaic-<uuid>.png` images rendered from mosaic ASCII art and its color map;
mosaic ASCII generation is enabled automatically. `--max-files` retains the
newest frame outputs, counting a PNG/JSON pair or a complete directory as one
output. Old directories are removed as a unit, and existing target directories
are not overwritten. Video preview processing can skip frames in any file mode.

For video input, `--time-range START_SECONDS END_SECONDS` limits processing to
a video-start-relative interval. Both bounds must be finite and non-negative,
with start before end. The interval includes the start and excludes the end;
frames before it are decoded but not analyzed, and decoding stops when the end
is reached. This uses decoded timestamps rather than frame-rate estimates and
applies to every video output mode. Original frame indices and timestamps are
preserved. With `--use-previews`, only in-range frames are submitted; when
combined with `--finish-after-two-frames`, the limit counts the first two
in-range decoded frames. Omitting `--time-range` keeps full-video processing.

Video records include `frameIndex`, `timestampMs`, and `mosaics`; a still-image
record uses `frameIndex: 0` and `timestampMs: null`. Each mosaic uses the
GraphQL enriched-mosaic JSON projection. When enabled, each frame record also
includes `completeImageAscii` for the whole frame. GraphQL `getRectangles`
returns a frame result object with `completeImageAscii` and `mosaics`; the
frame-results subscription also exposes the optional frame-level art.

ASCII art is included by default. Use `--no-ascii` to omit it, or
`--include-ascii-art false` as an explicit compatibility override. Whole-frame
ASCII is enabled by default when ASCII art is enabled; use
`--include-complete-image-ascii false` to omit it. When present, its color-to-
glyph mapping is shared with the enriched mosaics and sub-mosaics. Image input
and output use OpenCV's available image codecs, selected by the file extension.

For video input, `--use-previews` submits the next decoded frame to the shared
preview processor every 30 ms. If a calculation is still active, that frame is
dropped rather than queued. All output modes then emit only completed submitted
frames, using their original frame indices and timestamps. The default mode
still processes every frame; preview mode is not available for still images.

```sh
# Annotate a video
cargo run --release -p video-sentinel-exe -- \
  --input-video input.mp4 --output-mode same --output output.mp4 ordinary

# Annotate only completed preview frames
cargo run --release -p video-sentinel-exe -- \
  --input-video input.mp4 --output preview.mp4 --use-previews ordinary

# Stream enriched rectangles from one image
cargo run --release -p video-sentinel-exe -- \
  --image-file input.webp --output-mode stream --config session.yaml

# Save a rolling set of downscaled video frames, JSON records, and mosaic PNGs
mkdir -p frames
cargo run --release -p video-sentinel-exe -- \
--input-video input.mp4 --output-mode directory-per-frame-with-mosaic-file \
  --time-range 10 20 \
  --frame-width 320 --max-files 64 \
--frame-output-directory 'frames/frame-{frame_index}' \
  --config session.yaml

# Save an annotated still image with an object-detection session
cargo run --release -p video-sentinel-exe -- \
  --image-file input.png --output annotated.png object \
  --object-file target.png --object-rectangle 0,0,1,1
```

`--config` replaces the session subcommand and accepts either a top-level
session document or the ROS 2-style `session:` wrapper. Object-reference paths
in the YAML are resolved relative to the YAML file. For example, the executable
can load either [the WebRTC session example](adapters/video-sentinel-webrtc-exe/config/session.example.yaml)
or [the ROS 2 ordinary session example](lib/vs-ros2/config/ros2-session.example.yaml).
The executable supports ordinary, eye, and object RGB sessions; 3D triangle
sessions are not applicable to its image/video input.

For command-line object sessions, object-specific mosaic limits use the
`OBJECT_ID=COUNT` option. Object IDs are derived from each reference image's
filename without its extension; repeat the option for additional references.
Omitting the option or setting a count to `0` keeps all reference mosaics.
Mosaics are ranked by bounding-box area, largest first.
Object sessions include each detected object and its child mosaics in the
top-level results by default; pass `--show-sub-mosaics false` to return only
the objects.

## Usage: ROS 2

The ROS 2 node loads one YAML configuration at startup. ROS 2 must be installed
and its environment sourced so the node can discover the configured topics and
message types. Three working examples are included:

- Ordinary: [ros2-session.example.yaml](crates/vs-ros2/config/ros2-session.example.yaml)
- Eye: [ros2-session-eye.example.yaml](crates/vs-ros2/config/ros2-session-eye.example.yaml)
- Object: [ros2-session-object.example.yaml](crates/vs-ros2/config/ros2-session-object.example.yaml)
- 3D triangle:
  [ros2-session-3d-triangle.example.yaml](crates/vs-ros2/config/ros2-session-3d-triangle.example.yaml)

Run a configuration from the workspace root:

```sh
cargo run -p video-sentinel-ros2 --bin video_sentinel_ros2_node -- \
  --config crates/vs-ros2/config/ros2-session.example.yaml
```

Each configuration selects a `sensor_msgs/CompressedImage` input topic under
`topics.image`. By default, ordinary and eye sessions publish rectangles to
`/video_sentinel/sessions/<session-id>/rectangles`; object sessions publish
labelled rectangles to
`/video_sentinel/sessions/<session-id>/labelled_rectangles`. Set `topics.output`
to override the output topic. The node publishes
`vision_msgs/Detection2DArray`. ROS 2 output currently requires
`results: absolute`.

After initialization, each node publishes an `OK` status once per second to
the standard `/diagnostics` topic (`diagnostic_msgs/DiagnosticArray`). The
status name is the fully qualified node name and `session_id` is included in
its values. A heartbeat indicates the node's receive loop is running, not that
image processing or downstream subscribers are healthy; consumers should treat
missing heartbeats as stale and also account for ROS 2 discovery.

The 3D triangle configuration uses `topics.image` for RGB `sensor_msgs/Image`,
plus `topics.depth`, `topics.rgb_camera_info`, and
`topics.depth_camera_info`. It also subscribes to `tf2_msgs/TFMessage` on
`topics.tf` and `topics.tf_static` (whose subscription uses transient-local
durability). RGB/depth images are paired with the closest CameraInfo messages
only when their frame IDs match; CameraInfo timestamp age is not constrained
because calibration can be static or low-rate. The configured
`session.frame_max_time_difference_ms` tolerance (milliseconds; zero requires
an exact RGB/depth timestamp match) applies only to RGB/depth image pairs.
Unmatched input queues, including CameraInfo, and TF histories are bounded by
`max_pending_messages`.

The depth-to-RGB transform is looked up from TF at the depth image timestamp,
following paths through parent/child frames and interpolating dynamic
transforms when bracketing samples exist. There is no identity fallback for
different frame IDs, and `CameraInfo.R`/`P` are not treated as inter-camera
extrinsics. Missing paths or unavailable timestamps cause the pair to be
dropped. CameraInfo `K`/`D` are used for their respective camera; supported
distortion models are `plumb_bob`, `rational_polynomial`, and `none`.
Depth is read from `16UC1` (millimetres, zero invalid) or `32FC1` (metres);
row stride and endianness are honored, and non-positive/non-finite samples
and points behind the RGB camera are rejected. Registration uses OpenCV
`calib3d`'s native `undistortPoints` and `projectPoints` primitives with
separate depth and RGB intrinsics/resolutions, followed by a nearest-depth
z-buffer at RGB resolution. It does not use OpenCV contrib `registerDepth`;
this avoids its documented input/output resolution-size assumption in the
OpenCV 4.10.0 implementation. The node publishes a
`visualization_msgs/Marker` with `TRIANGLE_LIST` type, the RGB image header, and
empty points until triangle extraction is implemented. Its marker frame and
timestamp therefore identify the RGB optical frame and source image time.
The `/tf_static` subscriber requests reliable, transient-local QoS to match
the standard static-transform publisher.

These behaviors follow the official [OpenCV RGB-D module
documentation](https://docs.opencv.org/4.13.0/d2/d3a/group__rgbd.html) and the
[OpenCV camera calibration and 3D reconstruction documentation](https://docs.opencv.org/4.13.0/d9/d0c/group__calib3d.html),
ROS 2 [`sensor_msgs/Image`](https://docs.ros.org/en/rolling/p/sensor_msgs/msg/Image.html)
and [`sensor_msgs/CameraInfo`](https://docs.ros.org/en/rolling/p/sensor_msgs/msg/CameraInfo.html)
message definitions, [`tf2_msgs/TFMessage`](https://docs.ros.org/en/rolling/p/tf2_msgs/msg/TFMessage.html),
[`visualization_msgs/Marker`](https://docs.ros.org/en/rolling/p/visualization_msgs/msg/Marker.html),
and [REP-118 depth-image conventions](https://www.ros.org/reps/rep-0118.html).
CameraInfo's `R` is a rectification matrix and `P` is a projection matrix,
not a general inter-camera transform. For the geometry and limits behind
`registerDepth`, see the [OpenCV 4.10.0
implementation](https://github.com/opencv/opencv_contrib/blob/4.10.0/modules/rgbd/src/depth_registration.cpp).
The TF subscription follows ROS 2's [`tf2_msgs/TFMessage`](https://docs.ros.org/en/rolling/p/tf2_msgs/msg/TFMessage.html)
and [`geometry_msgs/TransformStamped`](https://docs.ros.org/en/rolling/p/geometry_msgs/msg/TransformStamped.html)
definitions; `TransformStamped` identifies the parent/child frames and the
timestamp for the transform.

The YAML session shapes follow these examples:

```yaml
# Ordinary
session:
  type: ordinary
  id: ordinary-camera
  basic_params:
    do_grayscale: true
    gradient_threshold: 15
    blur_kernel_size: 0
    min_area: 0.0
```

```yaml
# Eye tracking
session:
  type: eye
  id: eye-camera
  results: absolute
  basic_params:
    do_grayscale: true
    gradient_threshold: 15
    blur_kernel_size: 0
    min_area: 0.0
  eye_params:
    tile_params: { tile_x: 0.1, tile_y: 0.1 }
    bucket_delta: 0.05
    trace_params: { num_skeleton: 18 }
    target_similarity: 0.7
    do_adjust_similarity: true
```

```yaml
# Reference-object detection
session:
  type: object
  id: object-camera
  results: absolute
  basic_params:
    do_grayscale: true
    gradient_threshold: 15
    blur_kernel_size: 0
    min_area: 0.0
  object_detection_params:
    tile_params: { tile_x: 0.1, tile_y: 0.1 }
    bucket_delta: 0.05
    trace_params: { num_skeleton: 18 }
    target_similarity: 0.7
    do_adjust_similarity: true
    show_sub_mosaics: true
  reference_objects:
    - source: ascii_art
      object_id: target
      include_biggest_mosaics_number: 3
      ascii_art: |
        .##.
        ####
        .##.
      color_map:
        '.': { red: 0, green: 0, blue: 255 }
        '#': { red: 255, green: 0, blue: 0 }
```

Object references can also use `source: image_path` with an `image_path` and
`surrounding_rectangle`; relative image paths are resolved from the YAML file.
ASCII-art references may optionally provide `color_map`, a dictionary from
single characters to RGB objects with `red`, `green`, and `blue` channels
(0–255). Every non-whitespace character in the art must have a mapping when
`color_map` is provided; whitespace keeps its default rendering. Without a map,
the existing `#`-white and other-characters-black behavior is unchanged.
`include_biggest_mosaics_number` is per reference, ranks by bounding-box area,
and defaults to unlimited when omitted or set to `0`.
The node rejects missing reference images and empty ASCII-art references.

## Methodology

The pipeline processes each frame in stages:

1. **Prepare image slices.** An RGB image is optionally converted to grayscale.
   The configured gradient threshold is used to calculate slices within the
   image.
2. **Assemble mosaics.** Connected slices are grouped into components and
   summarized as mosaics, including their geometry and average color.
3. **Describe shape.** Tracking and object detection convert mosaics into
   relative coordinates and radial traces. A trace samples the mosaic around
   its center of mass using the configured number of skeleton directions.
4. **Match regions.** Traces are organized into spatial buckets using tile and
   bucket parameters. Candidate matches are compared against the
   `targetSimilarity` threshold. Eye sessions compare consecutive frames;
   object sessions compare frame regions against configured reference mosaics
   and return matching object labels.
5. **Return enriched results.** Results include region geometry and image
   statistics in absolute image coordinates or relative coordinates, according
   to the session's `results` mode. Each record includes its UUID and type.
   Object sessions include child mosaics in the top-level list by default and
   also retain them nested under their object; object entries are green and
   child mosaics blue. The GraphQL API returns these values directly, while the
   ROS 2 adapter publishes detection arrays.

## Session parameters

The values below are the generic session defaults. GraphQL create-session
mutations require parameter inputs explicitly, except that `blurKernelSize`
defaults to `0`, `minArea` defaults to `0.0`, and `includeAsciiArt`,
`includeCompleteImageAscii`, `doAdjustSimilarity`, and `showSubMosaics` default
to `true`. ROS 2 YAML applies these defaults when fields are omitted.

| Parameter | Default | Applies to | What it configures |
| --- | --- | --- | --- |
| `do_grayscale` | `true` | All sessions | Converts the input to grayscale before slice detection. |
| `gradient_threshold` | `15` | All sessions | Gradient cutoff used to identify image slices. |
| `blur_kernel_size` | `0` | All sessions | Square RGB blur kernel size applied before slice detection; zero disables blur. |
| `min_area` | `0.0` | All sessions | Minimum summed slice mass (in pixels) required for a connected component to become a mosaic; components with mass equal to this value are discarded. |
| `include_ascii_art` | `true` | All sessions | Include ASCII art for enriched mosaics and sub-mosaics. |
| `include_complete_image_ascii` | `true` | All sessions | Include whole-frame ASCII when `include_ascii_art` is enabled; color-to-glyph keys are shared with mosaic ASCII. |
| `results` | `absolute` | All sessions | Whether returned mosaic geometry uses image coordinates (`absolute`) or coordinates relative to the image (`relative`). ROS 2 publishing supports only `absolute`. |
| `tile_x` | `0.1` | Eye and object | Width of each spatial bucketing region as a fraction of the image width; valid values are greater than `0` and at most `1`. |
| `tile_y` | `0.1` | Eye and object | Height of each spatial bucketing region as a fraction of the image height; valid values are greater than `0` and at most `1`. |
| `bucket_delta` | `0.05` | Eye and object | Granularity for grouping mosaics by their area-to-bounding-circle-area ratio. |
| `num_skeleton` | `18` | Eye and object | Number of radial directions sampled to form a shape trace for matching. |
| `target_similarity` | `0.7` | Eye and object | Minimum trace similarity required to consider two regions a match. |
| `do_adjust_similarity` | `true` | Eye and object | Multiply rotation similarity by mass-density closeness; set to `false` to use rotation similarity alone. |
| `show_sub_mosaics` | `true` | Object | Also return each object's child mosaics in the top-level results. Nested child results remain available. |
| `reference_objects` | None | Object | Reference shapes used for detection. Provide one or more image-path or ASCII-art references. The video CLI requires at least one object reference. |
| `include_biggest_mosaics_number` | `0` (unlimited) | Each object reference | Maximum number of largest reference mosaics used in comparisons; `0` or omission includes all. |

Ordinary sessions use only the common image and result parameters; eye sessions
use the tracking parameters to compare regions in consecutive frames, and
object sessions use those same tracking parameters to compare frame regions
with reference objects. The video CLI's `--session-id` defaults to
`video-session`.

Set `min_area` in YAML or GraphQL `basicParams`, or use `--min-area` with the
CLI. Android's `BasicPreviewParams` accepts an optional `min_area`; omitted
values default to `0.0`.

Set `blur_kernel_size` in YAML or GraphQL `basicParams`, or use
`--blur-kernel-size` with the CLI. Android's `BasicPreviewParams` accepts a
`blur_kernel_size`; set it to `0` to disable blur.

Set `include_complete_image_ascii` in YAML or GraphQL `basicParams`, or use
`--include-complete-image-ascii` with the CLI. Android's `BasicPreviewParams`
accepts this as an optional setting and exposes the result through
`get_complete_image_ascii()`. Whole-frame ASCII is only produced when
`include_ascii_art` is also enabled.

Use `doAdjustSimilarity` in GraphQL, `do_adjust_similarity` in YAML, or
`--do-adjust-similarity false` with the CLI's eye or object subcommand. Android
preview parameters accept an optional `do_adjust_similarity`; `null` retains the
default. Regenerate Android bindings after updating the backend interface.
