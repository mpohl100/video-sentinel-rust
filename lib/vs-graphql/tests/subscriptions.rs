use std::time::Duration;

use async_graphql::Request;
use futures::StreamExt;
use vs_core::mosaics::Results;
use vs_core::slices::WrappedRgbImage;
use vs_graphql::graphql::{GraphqlAppState, create_schema_with_state};
use vs_service::service::{BasicParamsInput, GetRectanglesResult};

#[tokio::test]
async fn frame_subscription_keeps_timestamp_and_all_mosaics_together() {
    let state = GraphqlAppState::default();
    {
        let mut service = state.service.lock().await;
        service.create_ordinary_session(
            "stream-session",
            BasicParamsInput {
                do_grayscale: true,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: true,
                include_complete_image_ascii: true,
                min_area: 0.0,
                ..Default::default()
            },
            Results::Absolute,
        );
    }

    let frame_result = match state
        .service
        .lock()
        .await
        .get_rectangles(
            "stream-session",
            WrappedRgbImage::new_with_color(32, 32, [255, 255, 255]),
        )
        .await
    {
        GetRectanglesResult::Success(frame_result) => frame_result,
        GetRectanglesResult::SessionNotFound => panic!("configured session should exist"),
        GetRectanglesResult::ComputationFailed(error) => {
            panic!("rectangle computation should succeed: {error}")
        }
    };
    assert!(!frame_result.mosaics.is_empty());
    let expected_mosaic_count = frame_result.mosaics.len();

    let schema = create_schema_with_state(state.clone());
    let query = Request::new(
        r#"subscription {
            frameResults(sessionId: "stream-session") {
                sessionId
                frameTimestampMs
                completeImageAscii { asciiStr colorMap }
                mosaics { area label }
            }
        }"#,
    );
    let mut results = Box::pin(schema.execute_stream(query));

    let publisher_state = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        let _ = publisher_state.publish_frame_results("other-session", 1, Vec::new(), None);
        let _ = publisher_state.publish_frame_results(
            "stream-session",
            12_345,
            frame_result.mosaics,
            frame_result.complete_image_ascii,
        );
    });

    let response = tokio::time::timeout(Duration::from_secs(2), results.next())
        .await
        .expect("subscription should receive the frame")
        .expect("subscription stream should remain open");
    assert!(response.errors.is_empty(), "{:?}", response.errors);

    let payload = serde_json::to_value(response.data).expect("GraphQL data should serialize");
    let frame = &payload["frameResults"];
    assert_eq!(frame["sessionId"], "stream-session");
    assert_eq!(frame["frameTimestampMs"], 12_345);
    assert_eq!(
        frame["completeImageAscii"]["asciiStr"]
            .as_str()
            .unwrap()
            .lines()
            .count(),
        32
    );
    assert_eq!(frame["completeImageAscii"]["colorMap"]["a"]["red"], 255);
    assert_eq!(
        frame["mosaics"]
            .as_array()
            .expect("mosaics should be an array")
            .len(),
        expected_mosaic_count
    );
}
