//! Prism: a visualizer plugin of Music.
//!
//! A glass crystal hangs from a thin thread in a deep haze above still water. A beam of white light comes in from
//! the left, and the crystal splits it into a fan of thin colored rays at its right side. Each ray is 1 part of the
//! spectrum: the bass at the bottom of the fan and the treble at the top. A ray grows and lights up with its level.
//! It follows a rise at once and falls in about half a second. Each beat sends a pulse of light along the beam,
//! through the crystal and out along all the rays, so the hit crosses the screen in about 1 second. The bass pushes
//! the crystal, so it swings a little on its thread, and makes its facets glow. The treble lights specks of dust in
//! the rays. The water shows a dim mirror image of the rays. The cut of the crystal, the angle of the fan and the
//! hues of the rays come from the title and the artist. With no music, the crystal hangs dim with a faint beam and
//! short rays that drift slowly.
//!
//! The plugin is also a plain Rust library, so `cargo test` runs it with no WebAssembly.

#![cfg_attr(target_arch = "wasm32", no_std)]

use music_vis::math::{TAU, abs, bayer, clamp, cos, floor, fract, hash, hash2, sin, smooth, sqrt, unit};
use music_vis::{Canvas, Cover, Input, Layout, Part, Place, Rect, Visualizer, flag, ink};

music_vis::export!(Prism);

/// The smallest field where the parts of the screen stand in the 2 bottom corners, in columns and in rows.
pub const OWN_COLS: u32 = 150;
pub const OWN_ROWS: u32 = 96;
/// A field with fewer columns but with this many rows puts the parts in 1 column at the bottom, below the water.
pub const TALL_COLS: u32 = 60;
pub const TALL_ROWS: u32 = 110;
/// The side of the cover in the bottom left corner, in cells.
pub const COVER: u32 = 20;
/// The rows of the parts in 1 column at the bottom, with the padding.
const PARTS_ROWS: f32 = 56.0;
/// The most rays of a fan.
pub const MAX_RAYS: usize = 20;
/// The pulses of the beats that travel at the same time.
const PULSES: usize = 8;
/// The specks of dust.
pub const SPECKS: usize = 96;
/// The seconds that a pulse takes from the left edge to the ends of the rays, and the seconds of its fade there.
pub const TRAVEL: f32 = 1.0;
const AFTER: f32 = 0.3;
/// The seconds of each half of the change from 1 item to the next: the fade out and the fade in.
pub const HALF_CHANGE: f32 = 0.6;
/// How fast a level falls, in parts of the full level each second. A level rises at once.
const FALL: f32 = 2.0;
/// The levels of the test songs and of most music stay below 1. This gain lets a loud part reach the full fan.
const GAIN: f32 = 1.3;
/// The spring of the swing: its stiffness and its damping. The crystal swings 1 time past its place after a push.
const SPRING: f32 = 16.0;
const DAMP: f32 = 2.4;
/// The push of a rise of the bass, and the largest swing, in radians.
const KICK: f32 = 0.3;
pub const MAX_SWING: f32 = 0.09;
/// The spring moves in steps of this many seconds, so it stays stable when a frame is long.
const STEP: f32 = 1.0 / 120.0;
/// The mirror image in the water is this many times as high as the picture above the water.
const SQUASH: f32 = 0.6;
/// The cells round a part of the screen where no ray goes.
const MARGIN: f32 = 3.0;
/// The family of an ink: the accent ramp, for the white light and the glass. The hues of the rays are inks.
const ACCENT: u8 = 0;

/// The hues of the rays, from the bass to the treble. The mint and the lilac of the picture are cyan, green and
/// magenta.
const HUES: [[u8; 3]; 3] =
    [[ink::MAGENTA, ink::BLUE, ink::CYAN], [ink::MAGENTA, ink::CYAN, ink::GREEN], [ink::BLUE, ink::CYAN, ink::GREEN]];

/// The accent ramp from the ground to the brightest light. On a light theme, `CREST` is near black, so the ramp
/// stops at `HOVER`.
const DARK: [u8; 6] = [ink::GROUND, ink::DIM, ink::MID, ink::LIT, ink::HOVER, ink::CREST];
const LIGHT: [u8; 5] = [ink::GROUND, ink::DIM, ink::MID, ink::LIT, ink::HOVER];
/// The dim ramp of the mirror image in the water.
const LOW: [u8; 3] = [ink::GROUND, ink::DIM, ink::MID];

/// How much room a field has for the parts of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Room {
    /// The parts stand in the 2 bottom corners.
    Wide,
    /// The parts stand in 1 column at the bottom. The field has no room for the cover.
    Tall,
    /// The layout of Music.
    Small,
}

pub fn room(cols: u32, rows: u32) -> Room {
    if cols >= OWN_COLS && rows >= OWN_ROWS {
        Room::Wide
    } else if cols >= TALL_COLS && rows >= TALL_ROWS {
        Room::Tall
    } else {
        Room::Small
    }
}

/// The cut of the crystal and the shape of the fan of an item.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    /// The corners of the girdle, the widest line of the crystal: 4, 5 or 6.
    pub girdle: usize,
    /// The part of the height of the crystal above the girdle.
    pub up: f32,
    /// The half width of the girdle, in heights of the crystal.
    pub width: f32,
    /// The angle of the crystal on its thread when the item starts, in radians.
    pub spin: f32,
    /// The angle of the middle of the fan below the horizon, and the angle between its first and its last ray.
    pub tilt: f32,
    pub spread: f32,
    /// The angle of the beam above the horizon.
    pub rise: f32,
    /// The hues of the rays of the bass, of the mids and of the treble.
    pub hues: [u8; 3],
    /// The rays of the fan.
    pub rays: usize,
}

pub fn cut(seed: u32) -> Cut {
    let r = |k: u32| unit(hash2(seed, k));
    Cut {
        girdle: 4 + ((r(1) * 3.0) as usize).min(2),
        up: 0.32 + 0.1 * r(2),
        width: 0.26 + 0.08 * r(3),
        spin: TAU * r(4),
        tilt: 0.07 + 0.14 * r(5),
        spread: 0.46 + 0.2 * r(6),
        rise: 0.12 + 0.1 * r(7),
        hues: HUES[((r(8) * 3.0) as usize).min(2)],
        rays: 10 + ((r(9) * 7.0) as usize).min(6),
    }
}

/// Where the crystal and the water stand on a field when the crystal hangs still, in cells.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stage {
    /// The top of the thread, above the field. The crystal swings round this point.
    pub px: f32,
    pub py: f32,
    /// The middle of the girdle.
    pub gx: f32,
    pub gy: f32,
    /// The height of the crystal above and below the girdle, and the half width of the girdle.
    pub top: f32,
    pub bottom: f32,
    pub half: f32,
    /// The water line, as a row.
    pub water: f32,
}

pub fn stage(cols: usize, rows: usize, cut: &Cut) -> Stage {
    let (w, h) = (cols as f32, rows as f32);
    let tall = room(cols as u32, rows as u32) == Room::Tall;
    // In a tall field, the picture has the rows above the parts.
    let free = if tall { (h - PARTS_ROWS).max(h * 0.5) } else { h };
    let size = (free * 0.31).min(w * 0.22);
    let top = size * cut.up;
    let water = if tall { free * 0.88 } else { h * 0.72 };
    Stage { px: w * 0.5, py: -h * 0.2, gx: w * 0.5, gy: free * 0.17 + top, top, bottom: size - top, half: size * cut.width, water }
}

pub struct Prism {
    /// The seed of the item that shows, the seed of the item that plays, and whether the plugin saw an item.
    seed: u32,
    next: u32,
    started: bool,
    /// The light of the whole picture, 0 to 1. It falls and rises again when the item changes.
    fade: f32,
    cut: Cut,
    /// The level of each ray, and the levels of the bass, of the treble and of the whole sound. Each follows a rise
    /// at once and falls slowly.
    env: [f32; MAX_RAYS],
    bass: f32,
    treble: f32,
    loud: f32,
    /// The swing of the crystal on its thread in radians, its speed, and the bass of the last frame.
    swing: f32,
    swing_v: f32,
    last_bass: f32,
    /// Phases that wrap at 1 turn: the turn of the crystal round its thread, the slow drift of the picture with no
    /// music, the ripples of the water, the mist and the twinkle of the specks.
    spin: f32,
    sway: f32,
    water: f32,
    mist: f32,
    twinkle: f32,
    /// The age of each pulse in seconds, below 0 for no pulse, and its light.
    pulses: [f32; PULSES],
    power: [f32; PULSES],
    /// The place of each speck of dust, 0 to 1 across the region of the fan.
    specks: [[f32; 2]; SPECKS],
}

/// The seed of the picture of an item: a hash of its title and its artist.
fn seed_of(input: &Input) -> u32 {
    let mut seed = 0x811c_9dc5u32;
    for text in [input.title.as_str(), "\n", input.artist.as_str()] {
        for byte in text.bytes() {
            seed = (seed ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    }
    hash(seed)
}

/// The mean of the levels from the part `from` to the part `to` of the spectrum.
fn mean(levels: &[f32], from: f32, to: f32) -> f32 {
    let n = levels.len();
    if n == 0 {
        return 0.0;
    }
    let a = ((from * n as f32) as usize).min(n - 1);
    let b = ((to * n as f32 + 0.999) as usize).clamp(a + 1, n);
    levels[a..b].iter().sum::<f32>() / (b - a) as f32
}

/// A level that follows a rise at once and falls in about half a second.
fn follow(level: f32, target: f32, dt: f32) -> f32 {
    if target > level { target } else { (level - FALL * dt).max(target) }
}

/// A phase that wraps at 1 turn.
fn wrap(phase: f32) -> f32 {
    if phase >= TAU { phase - TAU } else { phase }
}

/// The angle of the direction `(dx, dy)` in radians, from -pi to pi. A positive angle points down. The SDK has no
/// `atan2`, so this is a polynomial with an error of about 0.0001.
pub fn angle(dx: f32, dy: f32) -> f32 {
    let (ax, ay) = (abs(dx), abs(dy));
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let t = if ay > ax { ax / ay } else { ay / ax };
    let s = t * t;
    let mut a = t * (0.999_866 + s * (-0.330_299_5 + s * (0.180_141 + s * (-0.085_133 + s * 0.020_835_1))));
    if ay > ax {
        a = TAU * 0.25 - a;
    }
    if dx < 0.0 {
        a = TAU * 0.5 - a;
    }
    if dy < 0.0 { -a } else { a }
}

/// The place where speck `k` starts, and its drift in parts of the region each second. Dust floats up slowly.
fn speck_home(k: usize) -> [f32; 2] {
    [unit(hash2(k as u32, 11)), unit(hash2(k as u32, 12))]
}

fn speck_drift(k: usize) -> (f32, f32) {
    (0.012 * (unit(hash2(k as u32, 13)) - 0.5), -0.002 - 0.01 * unit(hash2(k as u32, 14)))
}

/// The ink of `steps` at a level from 0 to 1, with an ordered dither between 2 steps.
fn step_of(steps: &[u8], tone: f32, col: i32, row: i32) -> u8 {
    let top = (steps.len() - 1) as f32;
    let level = clamp(tone, 0.0, 1.0) * top;
    let base = floor(level);
    let at = base as usize + usize::from(level - base > bayer(col, row));
    steps[at.min(steps.len() - 1)]
}

impl Prism {
    /// The swing of the crystal in radians.
    pub fn swing(&self) -> f32 {
        self.swing
    }

    /// The light of the whole picture, 0 to 1.
    pub fn fade(&self) -> f32 {
        self.fade
    }

    /// The cut of the item that shows.
    pub fn cut(&self) -> Cut {
        self.cut
    }

    fn show(&mut self, seed: u32) {
        self.seed = seed;
        self.cut = cut(seed);
        self.spin = self.cut.spin;
    }

    /// Move the state by the time of 1 frame.
    fn step(&mut self, input: &Input) {
        let seed = seed_of(input);
        if !self.started {
            self.started = true;
            self.next = seed;
            self.show(seed);
        }
        if input.has(flag::STILL) {
            // A still frame has no time and no bands. It shows the picture of the item with a full fan at a middle
            // level, as a spectrum of music has it: more bass than treble.
            self.next = seed;
            self.show(seed);
            self.fade = 1.0;
            (self.loud, self.bass, self.treble, self.last_bass) = (0.5, 0.45, 0.6, 0.45);
            (self.swing, self.swing_v) = (0.0, 0.0);
            (self.sway, self.water, self.mist, self.twinkle) = (0.0, 0.0, 0.0, 0.0);
            let rays = self.cut.rays as f32;
            for (i, env) in self.env.iter_mut().enumerate() {
                let f = (i as f32 + 0.5) / rays;
                *env = clamp(0.72 - 0.35 * f + 0.14 * sin(TAU * f * 2.0 + 0.6), 0.0, 1.0);
            }
            self.pulses = [-1.0; PULSES];
            for (k, speck) in self.specks.iter_mut().enumerate() {
                *speck = speck_home(k);
            }
            return;
        }
        let dt = input.dt;
        // The change of the item: the picture fades out, takes the cut of the new item and fades in.
        self.next = seed;
        if self.next != self.seed {
            self.fade -= dt / HALF_CHANGE;
            if self.fade <= 0.0 {
                self.fade = 0.0;
                self.show(self.next);
            }
        } else {
            self.fade = (self.fade + dt / HALF_CHANGE).min(1.0);
        }

        let levels = input.levels();
        let rays = self.cut.rays;
        for (i, env) in self.env.iter_mut().enumerate() {
            let target = if i < rays { mean(levels, i as f32 / rays as f32, (i + 1) as f32 / rays as f32) * GAIN } else { 0.0 };
            *env = follow(*env, clamp(target, 0.0, 1.0), dt);
        }
        self.bass = follow(self.bass, clamp(mean(levels, 0.0, 0.12) * GAIN, 0.0, 1.0), dt);
        // The treble is quieter than the bass in most music.
        self.treble = follow(self.treble, clamp(mean(levels, 0.6, 1.0) * GAIN * 1.6, 0.0, 1.0), dt);
        self.loud = follow(self.loud, clamp(input.loudness, 0.0, 1.0), dt);

        // A rise of the bass pushes the crystal the way it swings, as a push keeps a swing going. The spring
        // brings it back.
        let kick = (self.bass - self.last_bass).max(0.0);
        self.last_bass = self.bass;
        self.swing_v += kick * if self.swing_v >= 0.0 { KICK } else { -KICK };
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(STEP);
            self.swing_v += (-SPRING * self.swing - DAMP * self.swing_v) * h;
            self.swing += self.swing_v * h;
            left -= h;
        }
        if abs(self.swing) > MAX_SWING {
            self.swing = clamp(self.swing, -MAX_SWING, MAX_SWING);
            self.swing_v = 0.0;
        }

        // A louder sound turns the crystal faster.
        self.spin = wrap(self.spin + dt * (0.05 + 0.3 * self.loud));
        self.sway = wrap(self.sway + dt * 0.6);
        self.water = wrap(self.water + dt * (0.8 + 1.2 * self.loud));
        self.mist = wrap(self.mist + dt * 0.05);
        self.twinkle = wrap(self.twinkle + dt * (1.5 + 4.0 * self.treble));

        for age in &mut self.pulses {
            if *age >= 0.0 {
                *age += dt;
                if *age > TRAVEL + AFTER {
                    *age = -1.0;
                }
            }
        }
        if input.beat() {
            // A free slot, or the oldest pulse.
            let mut slot = 0;
            for k in 0..PULSES {
                if self.pulses[k] < 0.0 {
                    slot = k;
                    break;
                }
                if self.pulses[k] > self.pulses[slot] {
                    slot = k;
                }
            }
            self.pulses[slot] = 0.0;
            self.power[slot] = 0.55 + 0.6 * self.loud;
        }

        // The specks drift, faster with more treble.
        let pace = dt * (0.5 + 1.5 * self.treble);
        for (k, speck) in self.specks.iter_mut().enumerate() {
            let (vx, vy) = speck_drift(k);
            *speck = [fract(speck[0] + vx * pace), fract(speck[1] + vy * pace)];
        }
    }
}

/// The picture of 1 frame: the places and the light of each thing, for the size of the field.
struct Scene {
    rows: i32,
    light: bool,
    fade: f32,
    /// The pivot of the swing, and the cosine and the sine of the swing.
    px: f32,
    py: f32,
    rc: f32,
    rs: f32,
    /// The crystal when it hangs still: the middle of the girdle, the heights and the half width.
    gx: f32,
    gy: f32,
    top: f32,
    bottom: f32,
    half: f32,
    /// The x of the leftmost and of the rightmost corner, in half widths.
    lo: f32,
    hi: f32,
    /// The front facets: their first and last x in half widths, the shade above the girdle and below it.
    facets: [[f32; 4]; 4],
    nf: usize,
    /// The glow of the glass, the loudness that shines through it, and the gain of its light. On a light theme a
    /// strong ink is dark, so the glass is lighter there.
    glow: f32,
    shine: f32,
    gain: f32,
    /// The box of the crystal on the screen: first column, first row, last column, last row.
    gbox: [f32; 4],
    /// The middle of the crystal on the screen, and the radius of its glow.
    cx: f32,
    cy: f32,
    halo: f32,
    /// The beam: where it starts, its direction, its length, its half width and its light.
    sx: f32,
    sy: f32,
    bdx: f32,
    bdy: f32,
    blen: f32,
    bhw: f32,
    btone: f32,
    bbox: [f32; 4],
    /// The fan: its origin, the angle of the bass ray and the angle between 2 rays.
    ox: f32,
    oy: f32,
    rays: usize,
    first: f32,
    gap: f32,
    theta: [f32; MAX_RAYS],
    /// The length of each ray now, the length that it has at the full level, its light and its hue.
    len: [f32; MAX_RAYS],
    reach: [f32; MAX_RAYS],
    tone: [f32; MAX_RAYS],
    env: [f32; MAX_RAYS],
    hue: [u8; MAX_RAYS],
    /// The way of a pulse to the origin of the fan: the beam, then the glass.
    lead: f32,
    /// The place of each pulse on its way, and its light. The half length of a pulse.
    ps: [f32; PULSES],
    pw: [f32; PULSES],
    np: usize,
    hl: f32,
    /// The water line, the phase of the ripples and the phase of the mist.
    water: f32,
    wphase: f32,
    mist: f32,
}

impl Scene {
    fn new(vis: &Prism, input: &Input, cols: usize, rows: usize) -> Scene {
        let cut = &vis.cut;
        let st = stage(cols, rows, cut);
        let size = st.top + st.bottom;
        let small = room(cols as u32, rows as u32) == Room::Small;
        // The parts of the screen. A ray stops before a part, so the words stay clear. In a small field the cover
        // stands on the crystal, so the rays do not stop there.
        let mut parts = [Rect::default(); 6];
        let mut count = 0;
        if !small {
            for part in [Part::Cover, Part::Words, Part::Time, Part::Transport, Part::Next, Part::TopBar] {
                if let Some(rect) = input.part(part) {
                    parts[count] = rect;
                    count += 1;
                }
            }
        }
        let blocked = |x: f32, y: f32| {
            parts[..count].iter().any(|r| {
                x >= r.col as f32 - MARGIN
                    && x < (r.col + r.cols) as f32 + MARGIN
                    && y >= r.row as f32 - MARGIN
                    && y < (r.row + r.rows) as f32 + MARGIN
            })
        };

        // The swing, and a very slow sway that shows with no music.
        let phi = vis.swing + 0.006 * sin(vis.sway);
        let (rc, rs) = (cos(phi), sin(phi));
        let rot = |x: f32, y: f32| {
            let (dx, dy) = (x - st.px, y - st.py);
            (st.px + dx * rc - dy * rs, st.py + dx * rs + dy * rc)
        };

        // The corners of the girdle turn with the crystal. The x of a corner on the screen is the cosine of its
        // angle. A facet faces the viewer when the sine of its middle angle is above 0. The beam comes from the
        // left, so a facet that faces left is lit.
        let n = cut.girdle;
        let (mut lo, mut hi) = (1.0f32, -1.0f32);
        let mut facets = [[0.0f32; 4]; 4];
        let mut nf = 0;
        for j in 0..n {
            let a = vis.spin + TAU * j as f32 / n as f32;
            let b = a + TAU / n as f32;
            let (ca, cb) = (cos(a), cos(b));
            lo = lo.min(ca);
            hi = hi.max(ca);
            let mid = (a + b) * 0.5;
            let (face, side) = (sin(mid), cos(mid));
            if face > 0.0 && nf < 4 {
                let lit = (-side).max(0.0);
                facets[nf] = [ca.min(cb), ca.max(cb), 0.3 + 0.4 * lit + 0.3 * face, 0.2 + 0.3 * lit + 0.2 * face];
                nf += 1;
            }
        }

        // The beam goes into the crystal at the left of the girdle. The fan comes out at the right.
        let (ex, ey) = rot(st.gx + lo * st.half * 0.75, st.gy - 0.08 * st.top);
        let (ox, oy) = rot(st.gx + hi * st.half * 0.7, st.gy + 0.15 * st.bottom);
        let (bdx, bdy) = (cos(cut.rise), -sin(cut.rise));
        let mut blen = (ex + 2.0) / bdx;
        let mut k = 3.0;
        while k < blen {
            if blocked(ex - bdx * k, ey - bdy * k) {
                blen = k - 1.5;
                break;
            }
            k += 1.5;
        }
        let blen = blen.max(1.0);
        let (sx, sy) = (ex - bdx * blen, ey - bdy * blen);
        let bhw = 0.5 + size * 0.015 + 0.5 * vis.loud;
        let wide = bhw * 3.0 + 1.0;

        let rays = cut.rays;
        let gap = cut.spread / rays as f32;
        // The fan turns with the crystal, a little more than the crystal.
        let first = cut.tilt + cut.spread * 0.5 - gap * 0.5 + phi * 1.5;
        let mut theta = [0.0f32; MAX_RAYS];
        let mut len = [0.0f32; MAX_RAYS];
        let mut reach = [0.0f32; MAX_RAYS];
        let mut tone = [0.0f32; MAX_RAYS];
        let mut env = [0.0f32; MAX_RAYS];
        let mut hue = [ink::CYAN; MAX_RAYS];
        let mut far = 0.0f32;
        for i in 0..rays {
            let th = first - gap * i as f32;
            let (c, s) = (cos(th), sin(th));
            // A ray at the full level goes to the right edge, or to the water.
            let mut most = if c > 0.05 { (cols as f32 + 2.0 - ox) / c } else { 2.0 * cols as f32 };
            if s > 0.01 {
                most = most.min((st.water - oy) / s);
            }
            let mut d = 2.0;
            while d < most {
                if blocked(ox + c * d, oy + s * d) {
                    most = d - 1.5;
                    break;
                }
                d += 1.5;
            }
            let most = most.max(2.0);
            // With no music, a ray is short, and its length drifts slowly.
            let drift = 0.5 + 0.5 * sin(vis.sway * (1 + i % 2) as f32 + i as f32 * 1.7);
            let rest = most * (0.1 + 0.08 * drift);
            theta[i] = th;
            reach[i] = most;
            env[i] = vis.env[i];
            len[i] = rest + (most - rest) * vis.env[i];
            // A ray keeps its hue at the full level. Only a pulse makes it white.
            tone[i] = 0.18 + 0.62 * vis.env[i];
            hue[i] = cut.hues[(i * 3 / rays).min(2)];
            far = far.max(most);
        }

        // A pulse goes along the beam, through the glass and out along the rays in `TRAVEL` seconds.
        let lead = blen + sqrt((ox - ex) * (ox - ex) + (oy - ey) * (oy - ey));
        let speed = (lead + far) / TRAVEL;
        let hl = 2.0 + 0.025 * (lead + far);
        let mut ps = [0.0f32; PULSES];
        let mut pw = [0.0f32; PULSES];
        let mut np = 0;
        let mut in_glass = 0.0f32;
        for k in 0..PULSES {
            let age = vis.pulses[k];
            if age < 0.0 {
                continue;
            }
            let at = age * speed;
            let power =
                if age < TRAVEL { vis.power[k] * (1.0 - 0.3 * age / TRAVEL) } else { vis.power[k] * 0.7 * (1.0 - (age - TRAVEL) / AFTER) };
            if power <= 0.0 {
                continue;
            }
            // The glass lights while the pulse goes through it.
            let outside = (blen - at).max(at - lead).max(0.0);
            in_glass = in_glass.max(power * (1.0 - outside / hl).max(0.0));
            ps[np] = at;
            pw[np] = power;
            np += 1;
        }

        let (cx, cy) = rot(st.gx, st.gy);
        let reach_box = st.half + 2.0 + abs(phi) * (st.gy - st.py);
        Scene {
            rows: rows as i32,
            light: input.light(),
            fade: vis.fade,
            px: st.px,
            py: st.py,
            rc,
            rs,
            gx: st.gx,
            gy: st.gy,
            top: st.top,
            bottom: st.bottom,
            half: st.half,
            lo,
            hi,
            facets,
            nf,
            glow: clamp(0.2 + 0.8 * vis.bass + in_glass, 0.0, 1.4),
            shine: vis.loud,
            gain: if input.light() { 0.75 } else { 1.0 },
            gbox: [cx - reach_box, cy - st.top - 2.0, cx + reach_box, cy + st.bottom + 2.0],
            cx,
            cy,
            halo: size * 0.85,
            sx,
            sy,
            bdx,
            bdy,
            blen,
            bhw,
            btone: 0.25 + 0.75 * vis.loud,
            bbox: [sx.min(ex) - wide, sy.min(ey) - wide, sx.max(ex) + wide, sy.max(ey) + wide],
            ox,
            oy,
            rays,
            first,
            gap,
            theta,
            len,
            reach,
            tone,
            env,
            hue,
            lead,
            ps,
            pw,
            np,
            hl,
            water: st.water,
            wphase: vis.water,
            mist: vis.mist,
        }
    }

    fn inside(b: &[f32; 4], x: f32, y: f32) -> bool {
        x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]
    }

    /// The light of the glass at a point, or `None` outside the crystal.
    fn glass(&self, x: f32, y: f32) -> Option<f32> {
        // The point in the frame of the crystal when it hangs still.
        let (dx, dy) = (x - self.px, y - self.py);
        let lx = self.px + dx * self.rc + dy * self.rs - self.gx;
        let ly = self.py - dx * self.rs + dy * self.rc - self.gy;
        let t = if ly < 0.0 { (ly + self.top) / self.top } else { (self.bottom - ly) / self.bottom };
        if t <= 0.0 {
            return None;
        }
        // The half width of the crystal at this height. The 2 halves are pyramids, so it grows from the tips.
        let w = t * self.half;
        let (left, right) = (self.lo * w, self.hi * w);
        if lx < left - 0.5 || lx > right + 0.5 {
            return None;
        }
        let mut edge = lx - left < 0.6 || right - lx < 0.6 || abs(ly) < 0.55;
        let mut shade = 0.3;
        for f in &self.facets[..self.nf] {
            let (a, b) = (f[0] * w, f[1] * w);
            if abs(lx - a) < 0.45 || abs(lx - b) < 0.45 {
                edge = true;
            }
            if lx >= a && lx <= b {
                // The lower tip glows, as light gathers at the point of the crystal.
                shade = if ly < 0.0 { f[2] } else { f[3] + 0.35 * (1.0 - t) * self.glow };
            }
        }
        Some(if edge { 0.5 + 0.4 * self.glow } else { shade * (0.4 + 0.6 * self.glow) + 0.12 * self.shine })
    }

    /// The light of the beam at a point.
    fn beam(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - self.sx, y - self.sy);
        let along = dx * self.bdx + dy * self.bdy;
        if along < 0.0 || along > self.blen + 1.0 {
            return 0.0;
        }
        let perp = abs(dx * self.bdy - dy * self.bdx);
        let across = if perp < self.bhw {
            1.0
        } else {
            let g = 1.0 - (perp - self.bhw) / (2.0 * self.bhw);
            if g <= 0.0 {
                return 0.0;
            }
            0.35 * g * g
        };
        let mut t = self.btone * across * (0.4 + 0.6 * smooth(0.0, 10.0, along));
        for p in 0..self.np {
            let ds = abs(along - self.ps[p]);
            if ds < self.hl {
                t += self.pw[p] * (1.0 - ds / self.hl) * across;
            }
        }
        t
    }

    /// The light of the fan at a point, and the hue of the nearest ray. With `wide`, the light of a ray fills the
    /// gap to the next ray, for the specks of dust.
    fn ray(&self, x: f32, y: f32, wide: bool) -> (f32, u8) {
        let (dx, dy) = (x - self.ox, y - self.oy);
        if dx < -1.0 {
            return (0.0, ACCENT);
        }
        let d = sqrt(dx * dx + dy * dy);
        let a = angle(dx, dy);
        let k = (self.first - a) / self.gap;
        if k < -1.5 || k > self.rays as f32 + 0.5 {
            return (0.0, ACCENT);
        }
        let k0 = floor(k) as i32;
        let (mut best, mut hue) = (0.0f32, ACCENT);
        for i in [k0, k0 + 1] {
            if i < 0 || i >= self.rays as i32 {
                continue;
            }
            let i = i as usize;
            let perp = d * abs(a - self.theta[i]);
            // A ray is thin. It is a little wider far from the crystal and when it is loud.
            let hw = 0.38 + 0.0025 * d * (1.0 + 0.6 * self.env[i]);
            let across = if wide || perp < hw {
                1.0
            } else {
                let g = 1.0 - (perp - hw) / (1.2 * hw);
                if g <= 0.0 {
                    continue;
                }
                0.25 * g * g
            };
            // A ray fades out in the last third of its length, and it is a little dimmer far from the crystal.
            let along = smooth(self.len[i], self.len[i] * 0.7, d) * (1.0 - 0.3 * d / self.reach[i]);
            let mut t = self.tone[i] * along * across;
            if d < self.reach[i] && !wide {
                // A pulse lights each ray up to its full length, so the hit travels to the edge. A loud ray
                // lights more.
                for p in 0..self.np {
                    let ds = abs(self.lead + d - self.ps[p]);
                    if ds < self.hl {
                        t += self.pw[p] * (1.0 - ds / self.hl) * across * (1.2 + 0.4 * self.env[i]);
                    }
                }
            }
            if t > best {
                (best, hue) = (t, self.hue[i]);
            }
        }
        (best, hue)
    }

    /// The light at a point above the water, and its family: the accent for the glass and the beam, or a hue.
    fn light(&self, x: f32, y: f32) -> (f32, u8) {
        if Scene::inside(&self.gbox, x, y)
            && let Some(t) = self.glass(x, y)
        {
            return (t * self.gain, ACCENT);
        }
        let mut best = (0.0, ACCENT);
        if Scene::inside(&self.bbox, x, y) {
            best.0 = self.beam(x, y);
        }
        let ray = self.ray(x, y, false);
        if ray.0 > best.0 {
            best = ray;
        }
        best
    }

    /// The haze: a glow round the crystal and a band of mist above the water.
    fn haze(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let r = sqrt(dx * dx + dy * dy) / self.halo;
        let mut t = if r < 1.0 { 0.14 * self.glow * (1.0 - r) * (1.0 - r) } else { 0.0 };
        let band = smooth(self.water - self.rows as f32 * 0.08, self.water, y);
        if band > 0.0 {
            let drift = sin(x * 0.045 + self.mist) * sin(x * 0.017 - self.mist + 1.3);
            t += band * 0.06 * (0.6 + 0.4 * drift);
        }
        t * self.fade
    }

    fn paint(&self, tone: f32, family: u8, col: i32, row: i32) -> u8 {
        let tone = tone * self.fade;
        if tone <= 0.0 {
            ink::GROUND
        } else if family == ACCENT {
            if self.light { step_of(&LIGHT, tone, col, row) } else { step_of(&DARK, tone, col, row) }
        } else {
            // A hue does not turn to white on a light theme, where `CREST` is near black.
            let top = if self.light { family } else { ink::CREST };
            step_of(&[ink::GROUND, ink::dim(family), family, family, family, top], tone, col, row)
        }
    }

    /// The ink of a cell.
    fn cell(&self, col: i32, row: i32) -> u8 {
        let (x, y) = (col as f32 + 0.5, row as f32 + 0.5);
        if y < self.water {
            let (t, family) = self.light(x, y);
            let ink = self.paint(t, family, col, row);
            if ink != ink::GROUND {
                return ink;
            }
            // The haze is a loose stipple, not the grid of the dither.
            return if self.haze(x, y) > unit(hash2(col as u32, row as u32)) { ink::DIM } else { ink::GROUND };
        }
        let dy = y - self.water;
        if dy < 1.0 {
            // The water line glints.
            return self.paint(0.15 + 0.12 * sin(x * 0.21 + self.wphase), ACCENT, col, row);
        }
        // The mirror image: the picture above the water, upside down, lower, with ripples that move it to the
        // side and break it into lines.
        let depth = dy / (self.rows as f32 - self.water).max(1.0);
        let wobble = sin(dy * 0.9 - self.wphase * 2.0) * (0.6 + 1.6 * depth);
        let (t, family) = self.light(x + wobble, self.water - dy / SQUASH);
        let lines = 0.55 + 0.45 * sin(dy * 1.7 - self.wphase * 3.0);
        let t = t * 0.7 * (1.0 - 0.6 * depth) * lines * self.fade;
        if family == ACCENT { step_of(&LOW, t, col, row) } else { step_of(&[ink::GROUND, ink::dim(family), family], t, col, row) }
    }
}

impl Visualizer for Prism {
    const INFO: &'static str = "name = \"Prism\"\n\
        version = \"0.1.0\"\n\
        about = \"A hanging crystal splits a beam of light into a fan of rays, 1 for each part of the spectrum.\"\n";

    fn new() -> Prism {
        let mut specks = [[0.0f32; 2]; SPECKS];
        for (k, speck) in specks.iter_mut().enumerate() {
            *speck = speck_home(k);
        }
        Prism {
            seed: 0,
            next: 0,
            started: false,
            fade: 0.0,
            cut: cut(0),
            env: [0.0; MAX_RAYS],
            bass: 0.0,
            treble: 0.0,
            loud: 0.0,
            swing: 0.0,
            swing_v: 0.0,
            last_bass: 0.0,
            spin: 0.0,
            sway: 0.0,
            water: 0.0,
            mist: 0.0,
            twinkle: 0.0,
            pulses: [-1.0; PULSES],
            power: [0.0; PULSES],
            specks,
        }
    }

    fn layout(&self, input: &Input) -> Layout {
        match room(input.cols, input.rows) {
            // The crystal and the fan have the middle and the top of the screen. The parts stand in the 2 bottom
            // corners, below the fan.
            Room::Wide => Layout::standard()
                .place(Part::Cover, Place::BottomLeft)
                .place(Part::Words, Place::BottomLeft)
                .place(Part::Time, Place::BottomRight)
                .place(Part::Transport, Place::BottomRight)
                .place(Part::Next, Place::BottomRight)
                .cover_cells(COVER),
            // The crystal hangs above the parts. The field has no room for the cover.
            Room::Tall => Layout::standard()
                .hide(Part::Cover)
                .place(Part::Words, Place::Bottom)
                .place(Part::Time, Place::Bottom)
                .place(Part::Transport, Place::Bottom)
                .place(Part::Next, Place::Bottom),
            Room::Small => Layout::standard(),
        }
    }

    fn draw(&mut self, input: &Input, _cover: Option<Cover<'_>>, canvas: &mut Canvas<'_>) {
        let (cols, rows) = (canvas.cols(), canvas.rows());
        if cols < 2 || rows < 2 {
            canvas.clear(ink::GROUND);
            return;
        }
        self.step(input);
        let scene = Scene::new(self, input, cols, rows);
        let cells = canvas.cells();
        for row in 0..rows {
            let line = &mut cells[row * cols..(row + 1) * cols];
            for (col, cell) in line.iter_mut().enumerate() {
                *cell = scene.cell(col as i32, row as i32);
            }
        }

        // The thread goes from the top of the field to the upper tip of the crystal.
        let (dx, dy) = (scene.gx - scene.px, scene.gy - scene.top - scene.py);
        let (ax, ay) = (scene.px + dx * scene.rc - dy * scene.rs, scene.py + dx * scene.rs + dy * scene.rc);
        let thread = if scene.fade > 0.5 { ink::MID } else { ink::DIM };
        if scene.fade > 0.05 {
            let mut row = 0;
            while (row as f32 + 0.5) < ay - 0.5 {
                let y = row as f32 + 0.5;
                let x = scene.px + (ax - scene.px) * (y - scene.py) / (ay - scene.py);
                let col = floor(x) as i32;
                if matches!(canvas.get(col, row), ink::GROUND | ink::DIM) {
                    canvas.set(col, row, thread);
                }
                row += 1;
            }
        }

        // The specks of dust float in the region of the fan. The treble lights the specks in the rays.
        let x0 = scene.ox - (scene.top + scene.bottom) * 0.3;
        let span = (cols as f32 - x0).max(1.0);
        let big = cols > 320;
        let spark = scene.hue[scene.rays - 1];
        for (k, speck) in self.specks.iter().enumerate() {
            let (x, y) = (x0 + speck[0] * span, speck[1] * scene.water);
            if Scene::inside(&scene.gbox, x, y) && scene.glass(x, y).is_some() {
                continue;
            }
            let (t, hue) = scene.ray(x, y, true);
            let h = hash(k as u32 ^ 0x5eed);
            let rate = (1 + h % 4) as f32;
            let twinkle = 0.55 + 0.45 * sin(self.twinkle * rate + TAU * unit(h));
            let b = if hue == ACCENT { 0.22 * self.treble * twinkle } else { t * (0.3 + 1.2 * self.treble) * twinkle } * scene.fade;
            let threshold = 0.12 + 0.5 * unit(h >> 3);
            if b <= threshold {
                continue;
            }
            let ink = if b > 0.75 {
                if scene.light { spark } else { ink::CREST }
            } else if hue != ACCENT && b > 0.35 {
                hue
            } else {
                ink::dim(spark)
            };
            let (col, row) = (floor(x) as i32, floor(y) as i32);
            canvas.set(col, row, ink);
            if big {
                canvas.set(col + 1, row, ink);
                canvas.set(col, row + 1, ink);
                canvas.set(col + 1, row + 1, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_vis::{INPUT_SIZE, frame};

    /// An input for a field of `cols` by `rows` cells where each band has the level `level`.
    fn input(cols: u32, rows: u32, level: f32) -> Input {
        let mut input = Input::from_bytes(&[0; INPUT_SIZE]);
        (input.cols, input.rows, input.bands, input.dt) = (cols, rows, 48, 1.0 / 60.0);
        input.flags = flag::PLAYING | flag::ITEM;
        (input.loudness, input.levels, input.peaks) = (level, [level; 64], [level; 64]);
        (input.elapsed, input.duration) = (60.0, 240.0);
        input.title.set("Paper Satellites");
        input.artist.set("Hollow Coast");
        input
    }

    /// An input where only the bands from the part `from` to the part `to` of the spectrum have the level `level`.
    fn bands(cols: u32, rows: u32, from: f32, to: f32, level: f32) -> Input {
        let mut input = input(cols, rows, 0.0);
        for band in (from * 48.0) as usize..(to * 48.0) as usize {
            (input.levels[band], input.peaks[band]) = (level, level);
        }
        input.loudness = input.levels[..48].iter().sum::<f32>() / 48.0;
        input
    }

    /// The cells after `frames` frames of the same input.
    fn run(vis: &mut Prism, input: &Input, frames: usize) -> Vec<u8> {
        let mut cells = vec![0u8; (input.cols * input.rows) as usize];
        for _ in 0..frames {
            frame(vis, input, &[], &mut cells);
        }
        cells
    }

    fn count(cells: &[u8], inks: &[u8]) -> usize {
        cells.iter().filter(|c| inks.contains(c)).count()
    }

    /// The cells of `inks` in a region of a field of 240 columns.
    fn region(cells: &[u8], cols: (usize, usize), rows: (usize, usize), inks: &[u8]) -> usize {
        (rows.0..rows.1).map(|row| count(&cells[row * 240 + cols.0..row * 240 + cols.1], inks)).sum()
    }

    const RAYS: [u8; 7] = [ink::MAGENTA, ink::BLUE, ink::CYAN, ink::GREEN, ink::CREST, ink::HOVER, ink::LIT];
    const BRIGHT: [u8; 3] = [ink::LIT, ink::HOVER, ink::CREST];

    /// The rows of the fan at the right edge of the screen: the row where the bass ray and the treble ray reach the
    /// column `col`.
    fn fan_rows(vis: &Prism, col: f32) -> (f32, f32) {
        let st = stage(240, 150, &vis.cut());
        let c = vis.cut();
        let (ox, oy) = (st.gx + st.half * 0.7, st.gy + 0.15 * st.bottom);
        let gap = c.spread / c.rays as f32;
        let bass = c.tilt + c.spread * 0.5 - gap * 0.5;
        let treble = bass - gap * (c.rays - 1) as f32;
        let row = |th: f32| oy + (col - ox) * sin(th) / cos(th);
        (row(bass), row(treble))
    }

    #[test]
    fn the_angle_is_near_the_true_angle() {
        for k in 0..64 {
            let a = -3.1 + 6.2 * k as f32 / 63.0;
            let (dx, dy) = (cos(a) * 5.0, sin(a) * 5.0);
            assert!(abs(angle(dx, dy) - a) < 0.004, "{a} {}", angle(dx, dy));
        }
    }

    #[test]
    fn a_louder_sound_gives_a_brighter_beam() {
        // The beam is at the left of the crystal, in the rows above the water.
        let beam = |level: f32| {
            let cells = run(&mut Prism::new(), &input(240, 150, level), 90);
            (region(&cells, (0, 90), (0, 110), &[ink::DIM, ink::MID]), region(&cells, (0, 90), (0, 110), &BRIGHT))
        };
        let (rest, loud) = (beam(0.0), beam(0.8));
        // With no music the beam is faint. A loud sound makes it bright.
        assert!(rest.0 > 100 && rest.1 < 10 && loud.1 > 200, "{rest:?} {loud:?}");
    }

    #[test]
    fn a_louder_part_of_the_spectrum_gives_a_longer_ray() {
        let mut vis = Prism::new();
        run(&mut vis, &input(240, 150, 0.0), 60);
        let rest = vis.env[0];
        run(&mut vis, &input(240, 150, 0.7), 1);
        assert!(rest < 0.01 && vis.env[0] > 0.85, "{rest} {}", vis.env[0]);
        // The fan at the full level reaches the right part of the screen. At rest it does not.
        let far = |level: f32| {
            let cells = run(&mut Prism::new(), &input(240, 150, level), 90);
            region(&cells, (200, 240), (0, 110), &RAYS)
        };
        let (quiet, loud) = (far(0.0), far(0.8));
        assert!(quiet < 10 && loud > 100, "{quiet} {loud}");
    }

    #[test]
    fn the_bass_lights_the_bottom_of_the_fan_and_the_treble_the_top() {
        let mut vis = Prism::new();
        run(&mut vis, &input(240, 150, 0.0), 1);
        let (low, high) = fan_rows(&vis, 215.0);
        let middle = ((low + high) * 0.5) as usize;
        let (low, high) = (low as usize, high as usize);
        let lit = |from: f32, to: f32| {
            let cells = run(&mut Prism::new(), &bands(240, 150, from, to, 0.9), 90);
            let bottom = region(&cells, (205, 225), (middle, low + 3), &RAYS);
            let top = region(&cells, (205, 225), (high.saturating_sub(3), middle), &RAYS);
            (bottom, top)
        };
        let (bass_bottom, bass_top) = lit(0.0, 0.3);
        let (treble_bottom, treble_top) = lit(0.7, 1.0);
        assert!(bass_bottom > bass_top * 3 + 5, "{bass_bottom} {bass_top}");
        assert!(treble_top > treble_bottom * 3 + 5, "{treble_bottom} {treble_top}");
    }

    #[test]
    fn a_ray_rises_at_once_and_falls_in_about_half_a_second() {
        let mut vis = Prism::new();
        run(&mut vis, &input(240, 150, 0.9), 1);
        let full = vis.env[3];
        run(&mut vis, &input(240, 150, 0.0), 12);
        let soon = vis.env[3];
        run(&mut vis, &input(240, 150, 0.0), 30);
        assert!(full > 0.95 && soon > 0.4 && vis.env[3] < 0.01, "{full} {soon} {}", vis.env[3]);
    }

    #[test]
    fn a_beat_sends_a_pulse_from_the_beam_to_the_ends_of_the_rays() {
        // 2 runs of the same music. Only the first has a beat. The cells where the 2 runs differ show the pulse.
        let calm = input(240, 150, 0.3);
        let mut beat = calm;
        beat.flags |= flag::BEAT;
        let (mut hit, mut plain) = (Prism::new(), Prism::new());
        run(&mut hit, &calm, 90);
        run(&mut plain, &calm, 90);
        run(&mut hit, &beat, 1);
        run(&mut plain, &calm, 1);
        let mut differ = |frames: usize| {
            let (a, b) = (run(&mut hit, &calm, frames), run(&mut plain, &calm, frames));
            let side = |from: usize, to: usize| {
                (0..115).map(|row| (from..to).filter(|&col| a[row * 240 + col] != b[row * 240 + col]).count()).sum::<usize>()
            };
            (side(0, 100), side(150, 240))
        };
        // After 0.2 seconds the pulse is on the beam. After 0.8 seconds it is on the rays. Then it is gone.
        let early = differ(11);
        let late = differ(36);
        let gone = differ(60);
        assert!(early.0 > 20 && early.1 == 0, "{early:?}");
        assert!(late.1 > 20 && late.0 == 0, "{late:?}");
        assert_eq!(gone, (0, 0));
        // The pulse makes the rays white.
        let mut hit = Prism::new();
        run(&mut hit, &calm, 90);
        run(&mut hit, &beat, 1);
        let cells = run(&mut hit, &calm, 42);
        assert!(region(&cells, (150, 240), (0, 115), &[ink::CREST]) > 10);
    }

    #[test]
    fn a_beat_changes_less_than_a_quarter_of_the_field() {
        let calm = input(240, 150, 0.6);
        let mut vis = Prism::new();
        let mut cells = run(&mut vis, &calm, 90);
        let mut beat = calm;
        beat.flags |= flag::BEAT;
        let mut worst = 0;
        for k in 0..70 {
            let next = run(&mut vis, if k == 0 { &beat } else { &calm }, 1);
            worst = worst.max(cells.iter().zip(&next).filter(|(a, b)| a != b).count());
            cells = next;
        }
        assert!(worst < 240 * 150 / 4, "{worst}");
    }

    #[test]
    fn the_bass_swings_the_crystal_and_it_comes_back() {
        let mut vis = Prism::new();
        let quiet = input(240, 150, 0.0);
        let kick = bands(240, 150, 0.0, 0.15, 1.0);
        run(&mut vis, &quiet, 60);
        assert!(abs(vis.swing()) < 0.001);
        let mut most = 0.0f32;
        for _ in 0..6 {
            run(&mut vis, &kick, 1);
            for _ in 0..29 {
                run(&mut vis, &quiet, 1);
                most = most.max(abs(vis.swing()));
            }
        }
        assert!(most > 0.02 && most <= MAX_SWING, "{most}");
        run(&mut vis, &quiet, 400);
        assert!(abs(vis.swing()) < 0.002, "{}", vis.swing());
    }

    #[test]
    fn the_bass_makes_the_facets_glow() {
        // The crystal stands in the middle of the field, above the water.
        let glass = |level: f32| {
            let cells = run(&mut Prism::new(), &bands(240, 150, 0.0, 0.15, level), 90);
            region(&cells, (105, 135), (25, 75), &BRIGHT)
        };
        let (dark, bright) = (glass(0.0), glass(1.0));
        assert!(bright > dark + 60, "{dark} {bright}");
    }

    #[test]
    fn the_treble_lights_specks_in_the_rays() {
        // The treble alone lights the top rays. White cells there are specks: the rays have hues.
        let specks = |level: f32| {
            let mut vis = Prism::new();
            let quiet = input(240, 150, 0.0);
            run(&mut vis, &quiet, 30);
            let mut treble = bands(240, 150, 0.7, 1.0, level);
            treble.loudness = 0.0;
            let cells = run(&mut vis, &treble, 60);
            region(&cells, (140, 240), (0, 115), &[ink::CREST, ink::dim(ink::CYAN), ink::dim(ink::GREEN)])
        };
        let (none, some) = (specks(0.0), specks(1.0));
        assert!(some > none + 8, "{none} {some}");
    }

    #[test]
    fn the_water_shows_a_mirror_image_of_the_rays() {
        let water = |level: f32| {
            let cells = run(&mut Prism::new(), &input(240, 150, level), 90);
            region(
                &cells,
                (120, 240),
                (118, 150),
                &[
                    ink::DIM,
                    ink::MID,
                    ink::BLUE_DIM,
                    ink::CYAN_DIM,
                    ink::MAGENTA_DIM,
                    ink::GREEN_DIM,
                    ink::BLUE,
                    ink::CYAN,
                    ink::MAGENTA,
                    ink::GREEN,
                ],
            )
        };
        let (quiet, loud) = (water(0.0), water(0.9));
        assert!(loud > quiet + 100, "{quiet} {loud}");
    }

    #[test]
    fn each_item_has_its_own_cut_and_fan() {
        let first = input(240, 150, 0.5);
        let mut second = first;
        second.title.set("Undertow");
        let (a, b) = (cut(seed_of(&first)), cut(seed_of(&second)));
        assert_ne!(a, b);
        assert_ne!(run(&mut Prism::new(), &first, 60), run(&mut Prism::new(), &second, 60));
    }

    #[test]
    fn a_new_item_fades_out_and_in_with_its_own_cut() {
        let first = input(240, 150, 0.5);
        let mut second = first;
        second.title.set("Undertow");
        let mut vis = Prism::new();
        run(&mut vis, &first, 60);
        let old = vis.cut();
        assert_eq!(vis.fade(), 1.0);
        run(&mut vis, &second, 18);
        assert!(vis.fade() < 0.6 && vis.fade() > 0.3 && vis.cut() == old, "{}", vis.fade());
        run(&mut vis, &second, 30);
        assert!(vis.cut() != old && vis.fade() < 0.5, "{}", vis.fade());
        run(&mut vis, &second, 40);
        assert_eq!(vis.fade(), 1.0);
    }

    #[test]
    fn with_no_music_the_crystal_hangs_dim_and_the_rays_drift() {
        let quiet = input(240, 150, 0.0);
        let mut vis = Prism::new();
        let cells = run(&mut vis, &quiet, 90);
        // The crystal, the beam and short rays show, but no ray reaches the right part of the screen.
        assert!(count(&cells, &[ink::DIM, ink::MID, ink::LIT]) > 300);
        assert!(region(&cells, (110, 140), (20, 75), &[ink::MID, ink::LIT, ink::HOVER]) > 50);
        assert!(region(&cells, (190, 240), (0, 115), &RAYS) < 10);
        assert!(count(&cells, &[ink::CREST]) < 30);
        // The picture still moves.
        let later = run(&mut vis, &quiet, 120);
        assert_ne!(cells, later);
    }

    #[test]
    fn a_still_frame_shows_the_picture_and_does_not_move() {
        let mut still = input(240, 150, 0.0);
        still.flags |= flag::STILL;
        (still.dt, still.bands) = (0.0, 0);
        let mut vis = Prism::new();
        let cells = run(&mut vis, &still, 1);
        assert!(count(&cells, &[ink::MAGENTA, ink::BLUE, ink::CYAN, ink::GREEN]) > 300);
        assert!(region(&cells, (110, 140), (20, 75), &BRIGHT) > 50);
        assert_eq!(cells, run(&mut vis, &still, 1));
        assert_eq!(cells, run(&mut Prism::new(), &still, 1));
    }

    #[test]
    fn a_light_theme_has_no_white_cells() {
        // On a light theme, `CREST` is near black. The rays keep their hues.
        let mut light = input(240, 150, 0.9);
        light.flags |= flag::LIGHT;
        let mut beat = light;
        beat.flags |= flag::BEAT;
        let mut vis = Prism::new();
        run(&mut vis, &light, 60);
        run(&mut vis, &beat, 1);
        let cells = run(&mut vis, &light, 20);
        assert_eq!(count(&cells, &[ink::CREST]), 0);
        assert!(count(&cells, &[ink::MAGENTA, ink::BLUE, ink::CYAN, ink::GREEN]) > 300);
    }

    #[test]
    fn the_rays_stop_before_the_parts_of_the_screen() {
        let mut playing = input(240, 150, 1.0);
        let next = Rect { col: 150, row: 60, cols: 90, rows: 20 };
        playing.parts[Part::Next as usize] = next;
        let cells = run(&mut Prism::new(), &playing, 60);
        let on = region(&cells, (150, 240), (60, 80), &RAYS);
        assert_eq!(on, 0);
    }

    #[test]
    fn a_field_with_room_has_the_layout_of_the_plugin() {
        let layout = Prism::new().layout(&input(240, 150, 0.5));
        assert_eq!(layout.slot, [7, 7, 9, 9, 9, 1, 0, 0]);
        assert_eq!((layout.cover, layout.flags), (COVER, Layout::CALM));
        let tall = Prism::new().layout(&input(OWN_COLS - 1, 150, 0.5));
        assert_eq!(tall.slot, [0, 8, 8, 8, 8, 1, 0, 0]);
        assert_eq!(Prism::new().layout(&input(OWN_COLS - 1, TALL_ROWS - 1, 0.5)), Layout::standard());
        assert_eq!(Prism::new().layout(&input(240, OWN_ROWS - 1, 0.5)), Layout::standard());
    }

    #[test]
    fn a_very_small_field_and_a_very_large_field_draw() {
        for (cols, rows) in [(1, 1), (2, 2), (3, 40), (12, 8), (40, 3), (1024, 1024), (1024, 9)] {
            let mut vis = Prism::new();
            let mut beat = input(cols, rows, 0.8);
            beat.flags |= flag::BEAT;
            run(&mut vis, &beat, 1);
            let cells = run(&mut vis, &input(cols, rows, 0.8), 3);
            assert!(cells.iter().all(|c| usize::from(*c) < ink::COUNT), "{cols} by {rows}");
        }
    }
}
