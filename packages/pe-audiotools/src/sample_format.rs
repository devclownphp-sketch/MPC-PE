#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleFormat {
    None,
    U8,
    S16,
    S32,
    Flt,
    Dbl,
    U8p,
    S16p,
    S32p,
    Fltp,
    Dblp,
    S64,
    S64p,
    Dsd,
    S24,
}

impl SampleFormat {
    pub const fn bits_per_sample(self) -> usize {
        match self {
            Self::None => 0,
            Self::U8 | Self::U8p | Self::Dsd => 8,
            Self::S16 | Self::S16p => 16,
            Self::S24 => 24,
            Self::S32 | Self::S32p | Self::Flt | Self::Fltp => 32,
            Self::Dbl | Self::Dblp | Self::S64 | Self::S64p => 64,
        }
    }

    pub const fn bytes_per_sample(self) -> usize {
        self.bits_per_sample() >> 3
    }

    pub const fn is_planar(self) -> bool {
        matches!(
            self,
            Self::U8p | Self::S16p | Self::S32p | Self::Fltp | Self::Dblp | Self::S64p
        )
    }

    pub const fn frame_bytes(self, channels: usize) -> usize {
        self.bytes_per_sample().saturating_mul(channels)
    }
}
