/// Delay memory shared by any number of lines.
///
/// As in hardware digital reverbs, one ring holds every line and all of them
/// move through it together. A line is just an offset into the ring, with room
/// for its longest delay, plus one block, before the next line's offset.
///
/// Times are relative to the start of the current block.
#[derive(Debug)]
pub(crate) struct Memory<T> {
    cells: Vec<T>,
    head: usize,
    /// Samples since the last clear. Older cells read as silence, which makes
    /// clearing instant however long the memory is.
    age: usize,
}

impl<T: Copy + Default> Memory<T> {
    /// Allocates at least `len` cells.
    pub(crate) fn new(len: usize) -> Self {
        // Writing through `black_box` maps the pages now, not on the audio
        // thread.
        let mut cells = vec![T::default(); len.next_power_of_two()];
        std::hint::black_box(&mut cells).fill(T::default());
        Self {
            cells,
            head: 0,
            age: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.age = 0;
    }

    /// Ends the block, moving every line on by its length.
    pub(crate) fn advance(&mut self, block: usize) {
        self.head = self.head.wrapping_add(block);
        self.age = (self.age + block).min(self.cells.len());
    }

    /// Writes a whole block to `line`.
    #[inline]
    pub(crate) fn write(&mut self, line: usize, block: &[T]) {
        let start = self.head.wrapping_sub(line) & (self.cells.len() - 1);
        let (block, wrapped) = block.split_at(block.len().min(self.cells.len() - start));
        self.cells[start..start + block.len()].copy_from_slice(block);
        self.cells[..wrapped.len()].copy_from_slice(wrapped);
    }

    /// Fills `out` with consecutive samples of `line`, beginning with the one
    /// written `delay` samples before the start of this block.
    #[inline]
    pub(crate) fn read(&self, line: usize, delay: usize, out: &mut [T]) {
        let start = self.head.wrapping_sub(line + delay) & (self.cells.len() - 1);
        let first = out.len().min(self.cells.len() - start);
        let (block, wrapped) = out.split_at_mut(first);
        block.copy_from_slice(&self.cells[start..start + first]);
        wrapped.copy_from_slice(&self.cells[..wrapped.len()]);
        if delay > self.age {
            let stale = (delay - self.age).min(out.len());
            out[..stale].fill(T::default());
        }
    }
}

/// Splits a delay offset into whole samples, rounded down, and a fraction.
#[inline]
pub(crate) fn split(offset: f32) -> (isize, f32) {
    // `f32::floor` is a slow library call on baseline x86-64.
    let truncated = offset as i32;
    let whole = truncated - i32::from(offset < truncated as f32);
    (whole as isize, offset - whole as f32)
}

/// Third-order Lagrange interpolation weights for four consecutive samples,
/// oldest first, and a point `x` samples older than the third. Its gain never
/// exceeds one, so it is safe in feedback loops (Laakso et al., "Splitting the
/// Unit Delay", IEEE Signal Processing Magazine, 1996).
#[inline]
pub(crate) fn lagrange(x: f32) -> [f32; 4] {
    let (a, b, c) = (x + 1.0, x - 1.0, x - 2.0);
    [
        a * x * b / 6.0,
        -a * x * c / 2.0,
        a * b * c / 2.0,
        -x * b * c / 6.0,
    ]
}
