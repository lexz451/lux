//! What an icon looks like: where it is in its square, how large it looks, whether it's a
//! tile or a circle already, and its colors.

use std::f32::consts::PI;

use resvg::tiny_skia::Pixmap;

use crate::color::Lab;
use crate::picture::SIDE;

const N: usize = SIDE as usize;
/// Pixels with less than this don't count: shadows, and soft edges.
const OPAQUE: u8 = 140;
const HUES: usize = 36;

/// Left, top, right and bottom, the last two not in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Area {
    pub fn width(self) -> usize {
        self.right - self.left
    }
    pub fn height(self) -> usize {
        self.bottom - self.top
    }
}

pub struct Icon {
    pub area: Area,
    /// Drawn, or with something drawn on all four sides of it.
    filled: Vec<bool>,
    colors: Vec<Lab>,
    /// Of what is drawn, with its hollows filled up: how large it looks.
    pub outline: f32,
    /// Set for an icon that is a plate itself: its corners, from 0 (square) to 1 (a circle).
    pub plate: Option<f32>,
    /// The hue of most of its color, when it has one.
    pub hue: Option<f32>,
    /// How light it is along its outline.
    rim: Vec<f32>,
}

impl Icon {
    /// None for a picture with nothing to see.
    pub fn new(picture: &Pixmap) -> Option<Icon> {
        let pixels: Vec<_> = picture.pixels().iter().map(|p| p.demultiply()).collect();
        let mut drawn: Vec<bool> = pixels.iter().map(|p| p.alpha() > OPAQUE).collect();
        if drawn.iter().filter(|there| **there).count() < 200 {
            drawn = pixels.iter().map(|p| p.alpha() > 30).collect();
        }
        if drawn.iter().filter(|there| **there).count() < 200 {
            return None;
        }
        let rgb = |at: usize| [pixels[at].red(), pixels[at].green(), pixels[at].blue()];
        let colors: Vec<Lab> = (0..N * N)
            .map(|at| match pixels[at].alpha() {
                0 => Lab::default(),
                _ => Lab::new(rgb(at)),
            })
            .collect();

        let mut rows = vec![(N, 0); N];
        let mut columns = vec![(N, 0); N];
        for at in (0..N * N).filter(|at| drawn[*at]) {
            let (x, y) = (at % N, at / N);
            rows[y] = (rows[y].0.min(x), rows[y].1.max(x + 1));
            columns[x] = (columns[x].0.min(y), columns[x].1.max(y + 1));
        }
        let some = |lines: &[(usize, usize)]| {
            let first = lines.iter().position(|line| line.1 > 0).unwrap_or(0);
            let last = lines.iter().rposition(|line| line.1 > 0).unwrap_or(0);
            (first, last + 1)
        };
        let ((left, right), (top, bottom)) = (some(&columns), some(&rows));
        let area = Area {
            left,
            top,
            right,
            bottom,
        };
        let filled = (0..N * N)
            .map(|at| {
                let (x, y) = (at % N, at / N);
                (rows[y].0..rows[y].1).contains(&x) && (columns[x].0..columns[x].1).contains(&y)
            })
            .collect();

        let mut icon = Icon {
            area,
            filled,
            colors,
            outline: outline(&rows),
            plate: None,
            hue: None,
            rim: Vec::new(),
        };
        icon.look_at_colors(&drawn);
        icon.plate = icon.find_plate(&drawn);
        if icon.plate.is_some() {
            icon.leave_out_frame();
        }
        Some(icon)
    }

    fn inside(&self, x: usize, y: usize) -> bool {
        x < N && y < N && self.filled[y * N + x]
    }

    pub fn color(&self, x: usize, y: usize) -> Lab {
        self.colors[y.min(N - 1) * N + x.min(N - 1)]
    }

    /// Whether the outline is a square with round corners, or a circle, and all of it is
    /// drawn: a ring is no plate.
    fn find_plate(&self, drawn: &[bool]) -> Option<f32> {
        const GRID: usize = 128;
        let (w, h) = (self.area.width(), self.area.height());
        if !(0.94..1.065).contains(&(w as f32 / h as f32)) {
            return None;
        }
        let place = |at: usize| {
            let x = self.area.left + (at % GRID * 2 + 1) * w / (2 * GRID);
            let y = self.area.top + (at / GRID * 2 + 1) * h / (2 * GRID);
            y * N + x
        };
        let shape: Vec<bool> = (0..GRID * GRID).map(|at| self.filled[place(at)]).collect();
        let half = GRID as f32 / 2.0;
        let fits = |corner: f32| {
            let (mut both, mut one) = (0, 0);
            for (at, there) in shape.iter().enumerate() {
                let (x, y) = ((at % GRID) as f32 + 0.5, (at / GRID) as f32 + 0.5);
                let round = outside(x - half, y - half, half, corner * half) <= 0.0;
                both += i32::from(round && *there);
                one += i32::from(round || *there);
            }
            both as f32 / one as f32
        };
        let corners = (0..=16).map(|step| step as f32 / 16.0);
        let (fit, corner) =
            corners
                .map(|corner| (fits(corner), corner))
                .fold(
                    (0.0, 0.0),
                    |best, one| if one.0 > best.0 { one } else { best },
                );
        let solid = (0..GRID * GRID).filter(|at| drawn[place(*at)]).count();
        let whole = shape.iter().filter(|there| **there).count();
        (fit > 0.965 && solid as f32 > 0.93 * whole as f32).then_some(corner)
    }

    /// Thin edges in another tone, such as the lower edge of Adwaita's boxes, are no part
    /// of the plate's own picture: they'd be lines along the tile's edge.
    fn leave_out_frame(&mut self) {
        let area = self.area;
        let (w, h) = (area.width(), area.height());
        let side = w.min(h);
        // How much to take off, looking inwards from one side: `at` gives the pixel that is
        // so far in, and so far along.
        let frame = |length: usize, at: &dyn Fn(usize, usize) -> Lab| {
            let line = |depth: usize| {
                let mut line: Vec<f32> = (length / 4..length * 3 / 4)
                    .map(|along| at(depth, along).l)
                    .collect();
                line.sort_by(f32::total_cmp);
                line
            };
            // Its tone, when it has one all along.
            let tone = |depth: usize| {
                let line = line(depth);
                let even = line[line.len() * 19 / 20] - line[line.len() / 20] < 0.15;
                even.then(|| line[line.len() / 2])
            };
            // The last step from one tone to another: behind it is the ground. What is drawn
            // on the plate has no single tone, and so is no step.
            let last = (0..side * 12 / 100).rfind(|depth| {
                let (here, next) = (tone(*depth), tone(depth + 4));
                here.zip(next).is_some_and(|(a, b)| (a - b).abs() > 0.05)
            });
            last.map_or(0, |depth| depth + 4)
        };
        let Area {
            left,
            top,
            right,
            bottom,
        } = area;
        self.area = Area {
            left: left + frame(h, &|depth, along| self.color(left + depth, top + along)),
            top: top + frame(w, &|depth, along| self.color(left + along, top + depth)),
            right: right
                - frame(h, &|depth, along| {
                    self.color(right - 1 - depth, top + along)
                }),
            bottom: bottom
                - frame(w, &|depth, along| {
                    self.color(left + along, bottom - 1 - depth)
                }),
        };
    }

    fn look_at_colors(&mut self, drawn: &[bool]) {
        let mut hues = [0.0; HUES];
        let (mut all, mut colorful) = (0, 0);
        for color in (0..N * N).filter(|at| drawn[*at]).map(|at| self.colors[at]) {
            let chroma = color.chroma();
            all += 1;
            colorful += i32::from(chroma > 0.05);
            if chroma > 0.04 {
                let hue = (color.hue() + PI) / (2.0 * PI) * HUES as f32;
                hues[hue as usize % HUES] += chroma;
            }
        }
        let sum: f32 = hues.iter().sum();
        // With its neighbors: a color is rarely a single hue.
        let near = |at: usize| hues[(at + HUES - 1) % HUES] + hues[at] + hues[(at + 1) % HUES];
        let most = (0..HUES).max_by(|a, b| near(*a).total_cmp(&near(*b)));
        self.hue = most
            .filter(|at| colorful as f32 > 0.12 * all as f32 && near(*at) > 0.45 * sum)
            .map(|at| (at as f32 + 0.5) / HUES as f32 * 2.0 * PI - PI);

        const DEEP: usize = 7;
        let edge = |x: usize, y: usize| {
            let far = |x: usize, y: usize| self.inside(x, y);
            !(far(x + DEEP, y)
                && far(x, y + DEEP)
                && x >= DEEP
                && y >= DEEP
                && far(x - DEEP, y)
                && far(x, y - DEEP))
        };
        self.rim = (0..N * N)
            .filter(|at| drawn[*at] && edge(at % N, at / N))
            .map(|at| self.colors[at].l)
            .collect();
    }

    /// How well its outline can be seen on a plate this light, up to 0.3. The weak spots
    /// count: a strong one doesn't make up for them. What is darker than a dark plate looks
    /// like a hole in it, and counts for less.
    pub fn stands_out(&self, plate: f32) -> f32 {
        let darker = if plate < 0.6 { 0.3 } else { 1.0 };
        let differs = self.rim.iter().map(|l| {
            let more = l - plate;
            more.max(-more * darker).min(0.3)
        });
        differs.sum::<f32>() / self.rim.len().max(1) as f32
    }

    /// The ground of a plate, for each row the color just inside its left and its right edge.
    pub fn ground(&self) -> Vec<[Lab; 2]> {
        let Area { top, bottom, .. } = self.area;
        let (w, h) = (self.area.width(), self.area.height());
        let deep = (w * 35 / 1000).max(3);
        let rows: Vec<[Lab; 2]> = (top..bottom)
            .map(|y| {
                let y = y.clamp(top + deep, bottom - 1 - deep);
                let mut inside = (self.area.left..self.area.right).filter(|x| self.inside(*x, y));
                let first = inside.clone().next().unwrap_or(self.area.left);
                let last = inside.next_back().unwrap_or(self.area.right - 1);
                let (first, last) = if first + 2 * deep < last {
                    (first + deep, last - deep)
                } else {
                    let middle = usize::midpoint(first, last);
                    (middle, middle)
                };
                [self.color(first, y), self.color(last, y)]
            })
            .collect();
        // Smooth, from many rows: what is drawn near the edge shouldn't become stripes.
        let reach = (h / 10).max(3);
        (0..rows.len())
            .map(|at| {
                let near = &rows[at.saturating_sub(reach)..(at + reach + 1).min(rows.len())];
                [0, 1].map(|side| mean(near.iter().map(|row| row[side])))
            })
            .collect()
    }

    /// How far the ground is from what is drawn just inside the corners. A picture that goes
    /// to its edge has no ground to carry on.
    pub fn uneven(&self, ground: &[[Lab; 2]], corner: f32) -> f32 {
        // On the diagonal, from the middle to just inside the round corner.
        let out = 1.0 - corner * (1.0 - 0.5_f32.sqrt()) - 0.06;
        let (w, h) = (self.area.width() as f32, self.area.height() as f32);
        let corners = [(-1.0, 0), (1.0, 1)].into_iter().flat_map(|(right, side)| {
            [-1.0, 1.0].map(|down: f32| {
                let x = self.area.left as f32 + (1.0 + right * out) * w / 2.0;
                let y = self.area.top as f32 + (1.0 + down * out) * h / 2.0;
                let row = (y - self.area.top as f32) as usize;
                let here = (0..81).map(|at| {
                    self.color(
                        x as usize + at % 9 - 4,
                        (y as usize + at / 9).saturating_sub(4),
                    )
                });
                mean(here).distance(ground[row.min(ground.len() - 1)][side])
            })
        });
        corners.sum::<f32>() / 4.0
    }

    /// For each pixel how far it is inside the outline: 0 on it, 1 from `soft` pixels on.
    pub fn depth(&self, soft: usize) -> Vec<f32> {
        // Sums from the top left, so that every square costs the same.
        let mut sums = vec![0u32; (N + 1) * (N + 1)];
        for y in 0..N {
            let mut row = 0;
            for x in 0..N {
                row += u32::from(self.filled[y * N + x]);
                sums[(y + 1) * (N + 1) + x + 1] = sums[y * (N + 1) + x + 1] + row;
            }
        }
        (0..N * N)
            .map(|at| {
                let (x, y) = (at % N, at / N);
                let (left, right) = (x.saturating_sub(soft), (x + soft + 1).min(N));
                let (top, bottom) = (y.saturating_sub(soft), (y + soft + 1).min(N));
                let sum = |x: usize, y: usize| sums[y * (N + 1) + x];
                let there =
                    sum(right, bottom) + sum(left, top) - sum(left, bottom) - sum(right, top);
                let part = there as f32 / ((2 * soft + 1) * (2 * soft + 1)) as f32;
                ((part - 0.5) * 2.0).clamp(0.0, 1.0)
            })
            .collect()
    }
}

pub fn mean(colors: impl Iterator<Item = Lab>) -> Lab {
    let mut sum = Lab::default();
    let mut count = 0.0_f32;
    for color in colors {
        sum.l += color.l;
        sum.a += color.a;
        sum.b += color.b;
        count += 1.0;
    }
    let count = count.max(1.0);
    Lab {
        l: sum.l / count,
        a: sum.a / count,
        b: sum.b / count,
    }
}

/// How far a point is outside a square around 0 with round corners, or inside (below 0).
pub fn outside(x: f32, y: f32, half: f32, corner: f32) -> f32 {
    let (x, y) = (x.abs() - half + corner, y.abs() - half + corner);
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - corner
}

/// The area inside a string pulled around the rows.
fn outline(rows: &[(usize, usize)]) -> f32 {
    let ends = rows.iter().enumerate().filter(|(_, row)| row.1 > 0);
    let mut points: Vec<(i64, i64)> = ends
        .flat_map(|(y, (left, right))| {
            [(*left, y), (*left, y + 1), (*right, y), (*right, y + 1)]
                .map(|(x, y)| (x as i64, y as i64))
        })
        .collect();
    points.sort_unstable();
    let half = |points: &mut dyn Iterator<Item = &(i64, i64)>| {
        let mut half: Vec<(i64, i64)> = Vec::new();
        for p in points {
            while let [.., a, b] = half[..] {
                if (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) > 0 {
                    break;
                }
                half.pop();
            }
            half.push(*p);
        }
        half.pop();
        half
    };
    let mut around = half(&mut points.iter());
    around.extend(half(&mut points.iter().rev()));
    let next = around.iter().cycle().skip(1);
    let twice: i64 = around
        .iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    twice.unsigned_abs() as f32 / 2.0
}
