//! Measures how long the graphics hardware takes, a few frames late.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use eframe::wgpu;

/// What a device needs so that [`Timer`] works.
pub(super) const FEATURES: wgpu::Features =
    wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
const SIZE: u64 = 16;

pub(super) struct Timer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    readable: wgpu::Buffer,
    /// Milliseconds per tick.
    tick: f64,
    state: State,
}

/// One measurement is made at a time.
enum State {
    Idle,
    /// Commands were recorded, for so many pixels.
    Recorded(u64),
    /// The result is on its way; the flag says that it arrived.
    Reading(u64, Arc<AtomicBool>),
}

impl Timer {
    /// Returns nothing if the device cannot tell the time.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(FEATURES) {
            return None;
        }
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("board timer"),
                size: SIZE,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("board timer"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readable: buffer(wgpu::BufferUsages::MAP_READ),
            tick: f64::from(queue.get_timestamp_period()) / 1e6,
            state: State::Idle,
        })
    }

    /// Milliseconds per pixel of a frame that finished since the last call. The
    /// commands of the last frame must have been submitted.
    pub fn poll(&mut self) -> Option<f64> {
        match &self.state {
            State::Idle => None,
            State::Recorded(pixels) => {
                let arrived = Arc::new(AtomicBool::new(false));
                let flag = arrived.clone();
                self.readable
                    .map_async(wgpu::MapMode::Read, .., move |result| {
                        flag.store(result.is_ok(), Ordering::Release);
                    });
                self.state = State::Reading(*pixels, arrived);
                None
            }
            State::Reading(pixels, arrived) if arrived.load(Ordering::Acquire) => {
                let stamps: Option<[u64; 2]> = self
                    .readable
                    .get_mapped_range(..)
                    .ok()
                    .map(|bytes| bytemuck::pod_read_unaligned(&bytes));
                let cost = stamps.and_then(|[start, end]| {
                    let time = end.checked_sub(start).filter(|time| *time > 0)?;
                    Some(time as f64 * self.tick / *pixels as f64)
                });
                self.readable.unmap();
                self.state = State::Idle;
                cost
            }
            State::Reading(..) => None,
        }
    }

    /// Starts measuring, unless the last measurement is still on its way.
    pub fn start(&self, encoder: &mut wgpu::CommandEncoder) -> bool {
        let idle = matches!(self.state, State::Idle);
        if idle {
            encoder.write_timestamp(&self.queries, 0);
        }
        idle
    }

    /// Ends what a successful [`Self::start`] began.
    pub fn stop(&mut self, encoder: &mut wgpu::CommandEncoder, pixels: u64) {
        encoder.write_timestamp(&self.queries, 1);
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.readable, 0, SIZE);
        self.state = State::Recorded(pixels);
    }
}
