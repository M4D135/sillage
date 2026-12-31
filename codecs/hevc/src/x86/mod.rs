//! AVX2 kernels for whole blocks. Each gives the samples of the portable
//! code it stands for, or refuses a block, which that code then handles.
//! They run on any processor that has AVX2, whatever the build targets.
#![allow(unsafe_op_in_unsafe_fn)]

pub(crate) use crate::blocks::{bytes, bytes_mut, end};

pub(crate) mod filters;
pub(crate) mod inter;
pub(crate) mod transform;

#[cfg(test)]
pub(crate) use inter::SLACK;
pub(crate) use inter::interpolate;

/// Whether the kernels can run: known when building for x86-64-v3, looked
/// up once otherwise.
#[inline(always)]
pub(crate) fn available() -> bool {
    std::is_x86_feature_detected!("avx2")
}
