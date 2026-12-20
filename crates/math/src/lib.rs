//! Deterministic math shared by the simulation and both engines.
//!
//! Anything that can change a battle's outcome must use these types and never
//! `f32`/`f64`. Floating point can round differently between WASM, x86 and ARM
//! (fused multiply-add, libm versions), and one differing bit breaks replays and
//! lockstep multiplayer.

mod fx;
mod rng;
mod vec2;

pub use fx::Fx;
pub use rng::Rng;
pub use vec2::Vec2;

/// FNV-1a 64-bit hasher for state checksums. Its output is fixed forever, unlike
/// `std`'s `DefaultHasher`. Multiplayer peers compare checksums to detect desyncs.
#[derive(Clone, Debug)]
pub struct Checksum(u64);

impl Default for Checksum {
    fn default() -> Self {
        Checksum(0xcbf2_9ce4_8422_2325)
    }
}

impl Checksum {
    pub fn write_u64(&mut self, v: u64) {
        for byte in v.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    pub fn write_fx(&mut self, v: Fx) {
        self.write_i64(v.raw());
    }

    pub fn write_vec2(&mut self, v: Vec2) {
        self.write_fx(v.x);
        self.write_fx(v.y);
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}
