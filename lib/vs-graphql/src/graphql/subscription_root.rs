#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use async_graphql::{Context, Error, Result, Subscription};
use futures::{Stream, stream};

use super::{FrameResultsGql, app_state};

pub struct SubscriptionRoot;

#[Subscription]
impl SubscriptionRoot {
    async fn frame_results(
        &self,
        ctx: &Context<'_>,
        session_id: String,
    ) -> Result<impl Stream<Item = Result<FrameResultsGql>>> {
        let state = app_state(ctx)?;
        let receiver = state.subscribe_frame_results();
        // Register before yielding so frame events stay buffered during setup.
        tokio::task::yield_now().await;

        Ok(stream::unfold(
            (receiver, session_id),
            |(mut receiver, session_id)| async move {
                loop {
                    match receiver.recv().await {
                        Ok(event) if event.belongs_to_session(&session_id) => {
                            return Some((Ok(event), (receiver, session_id)));
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => {
                            let error = Error::new(format!(
                                "frame-results subscription lagged and missed {count} event(s)"
                            ));
                            return Some((Err(error), (receiver, session_id)));
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        ))
    }
}
