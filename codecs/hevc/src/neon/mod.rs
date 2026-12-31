//! NEON kernels for whole blocks. Each gives the samples of the portable
//! code it stands for, or refuses a block, which that code then handles.
#![allow(unsafe_op_in_unsafe_fn)]

pub(crate) mod filters;
pub(crate) mod inter;
pub(crate) mod transform;

#[cfg(test)]
pub(crate) use inter::SLACK;
pub(crate) use inter::interpolate;

/// NEON is part of any processor these modules are built for.
#[inline(always)]
pub(crate) const fn available() -> bool {
    true
}
