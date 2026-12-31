//! AVX2 kernels for whole blocks. Each gives the samples of the portable
//! code it stands for, or refuses a block, which that code then handles.
//! They run on any processor that has AVX2, whatever the build targets.
#![allow(unsafe_op_in_unsafe_fn)]

pub(crate) mod inter;
pub(crate) mod transform;

/// Whether the kernels can run: known when building for x86-64-v3, looked
/// up once otherwise.
#[inline(always)]
pub(crate) fn available() -> bool {
    std::is_x86_feature_detected!("avx2")
}

/// The first element past `cols` ones on the last of `rows` rows, `stride`
/// apart from `first` on. `None` without rows, or past the address space.
#[inline]
pub(crate) fn end(first: usize, stride: usize, (cols, rows): (usize, usize)) -> Option<usize> {
    let last = rows.checked_sub(1)?.checked_mul(stride)?;
    last.checked_add(first)?.checked_add(cols)
}
