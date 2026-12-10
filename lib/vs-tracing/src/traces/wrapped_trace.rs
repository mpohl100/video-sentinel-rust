#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use std::sync::{Arc, Mutex};

use super::{ComparisonParams, Trace};
use crate::ring::Pizza;
use crate::traces::Skeleton;

#[derive(Clone)]
pub struct WrappedTrace {
    trace: Arc<Mutex<Trace>>,
}

impl WrappedTrace {
    #[must_use]
    pub fn new(trace: Trace) -> Self {
        Self {
            trace: Arc::new(Mutex::new(trace)),
        }
    }

    #[must_use]
    pub fn compare_with(&self, params: ComparisonParams, other: &WrappedTrace) -> f64 {
        // If both point to the same return 1.0
        if Arc::ptr_eq(&self.trace, &other.trace) {
            return 1.0;
        }
        let mut self_trace = self.trace.lock().unwrap();
        let mut other_trace = other.trace.lock().unwrap();
        self_trace.compare_with(params, &mut other_trace)
    }

    #[must_use]
    pub fn to_pizza(&self) -> Pizza {
        let trace = self.trace.lock().unwrap();
        trace.to_pizza()
    }

    #[must_use]
    pub fn get_skeleton(&self) -> Skeleton {
        let trace = self.trace.lock().unwrap();
        trace.get_skeleton()
    }
}
