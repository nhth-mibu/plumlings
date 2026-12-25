//! Puts H.264 pictures into an MP4 file: one silent video track, which every player understands.

struct Sample {
    /// Its place in the clip, in pictures.
    at: u32,
    size: u32,
    key: bool,
}

pub struct Film {
    side: u32,
    fps: u32,
    sps: Vec<u8>,
    pps: Vec<u8>,
    data: Vec<u8>,
    samples: Vec<Sample>,
}

fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let n = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = (n as u32).to_be_bytes().to_vec();
    out.extend(kind);
    parts.iter().for_each(|p| out.extend(*p));
    out
}

fn words(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|n| n.to_be_bytes()).collect()
}

/// The units in a stream that marks each one with 00 00 01.
fn units(b: &[u8]) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..b.len().saturating_sub(2)).filter(|i| b[*i..*i + 3] == [0, 0, 1]).collect();
    starts
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let end = starts.get(k + 1).copied().unwrap_or(b.len());
            let mut u = &b[s + 3..end];
            // Zeros before the next mark belong to the mark; a unit never ends in one.
            while let [rest @ .., 0] = u {
                u = rest;
            }
            u
        })
        .filter(|u| !u.is_empty())
        .collect()
}

const TURN: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

impl Film {
    pub fn new(side: u32, fps: u32) -> Film {
        Film { side, fps, sps: vec![], pps: vec![], data: vec![], samples: vec![] }
    }

    /// Adds the picture with this number; numbers may skip.
    pub fn add(&mut self, at: u32, stream: &[u8]) {
        if self.samples.last().is_some_and(|s| s.at >= at) {
            return;
        }
        let before = self.data.len();
        let mut key = false;
        for u in units(stream) {
            match u[0] & 31 {
                7 => self.sps = u.to_vec(),
                8 => self.pps = u.to_vec(),
                k => {
                    key |= k == 5;
                    self.data.extend((u.len() as u32).to_be_bytes());
                    self.data.extend(u);
                }
            }
        }
        let size = (self.data.len() - before) as u32;
        // An encoder may leave a picture out; the one before simply stays longer.
        if size > 0 {
            self.samples.push(Sample { at, size, key });
        }
    }

    /// The whole file, with the last picture shown until picture `end`.
    pub fn finish(self, end: u32) -> Option<Vec<u8>> {
        let first = self.samples.first()?.at;
        if self.sps.len() < 4 || self.pps.is_empty() {
            return None;
        }
        let end = end.max(self.samples.last()?.at + 1);
        let n = self.samples.len() as u32;
        let long = end - first;
        let next = self.samples.iter().skip(1).map(|s| s.at).chain([end]);
        let times: Vec<u32> = self.samples.iter().zip(next).flat_map(|(s, t)| [1, t - s.at]).collect();
        let keys: Vec<u32> = (1..).zip(&self.samples).filter(|(_, s)| s.key).map(|(i, _)| i).collect();
        let sizes: Vec<u32> = self.samples.iter().map(|s| s.size).collect();
        let side = (self.side as u16).to_be_bytes();

        let avcc = boxed(b"avcC", &[
            &[1, self.sps[1], self.sps[2], self.sps[3], 0xff, 0xe1],
            &(self.sps.len() as u16).to_be_bytes(),
            &self.sps,
            &[1],
            &(self.pps.len() as u16).to_be_bytes(),
            &self.pps,
        ]);
        let avc1 = boxed(b"avc1", &[&[0, 0, 0, 0, 0, 0, 0, 1], &[0; 16], &side, &side, &words(&[0x48_0000, 0x48_0000, 0]), &[0, 1], &[0; 32], &[0, 24, 0xff, 0xff], &avcc]);
        let file = boxed(b"ftyp", &[b"isom", &words(&[512]), b"isomiso2avc1mp41"]);

        // The index goes first, so the clip starts while it is still loading. Its own size decides
        // where the pictures begin, and does not depend on that number.
        let index = |start: u32| {
            // Without this list every picture counts as a place to start from, so an empty one says "nowhere".
            let stss = if keys.len() == self.samples.len() { vec![] } else { boxed(b"stss", &[&words(&[0, keys.len() as u32]), &words(&keys)]) };
            let stbl = boxed(b"stbl", &[
                &boxed(b"stsd", &[&words(&[0, 1]), &avc1]),
                &boxed(b"stts", &[&words(&[0, n]), &words(&times)]),
                &stss,
                &boxed(b"stsc", &[&words(&[0, 1, 1, n, 1])]),
                &boxed(b"stsz", &[&words(&[0, 0, n]), &words(&sizes)]),
                &boxed(b"stco", &[&words(&[0, 1, start])]),
            ]);
            let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&words(&[0, 1]), &boxed(b"url ", &[&words(&[1])])])]);
            let minf = boxed(b"minf", &[&boxed(b"vmhd", &[&words(&[1, 0, 0])]), &dinf, &stbl]);
            let mdia = boxed(b"mdia", &[
                &boxed(b"mdhd", &[&words(&[0, 0, 0, self.fps, long, 0x55c4_0000])]),
                &boxed(b"hdlr", &[&words(&[0, 0]), b"vide", &[0; 12], b"Plumlings\0"]),
                &minf,
            ]);
            let tkhd = boxed(b"tkhd", &[&words(&[3, 0, 0, 1, 0, long, 0, 0, 0, 0]), &words(&TURN), &words(&[self.side << 16, self.side << 16])]);
            let mvhd = boxed(b"mvhd", &[&words(&[0, 0, 0, self.fps, long, 0x10000, 0x0100_0000, 0, 0]), &words(&TURN), &[0; 24], &words(&[2])]);
            boxed(b"moov", &[&mvhd, &boxed(b"trak", &[&tkhd, &mdia])])
        };
        let start = file.len() + index(0).len() + 8;
        Some([file, index(start as u32), boxed(b"mdat", &[&self.data])].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_cut_at_their_marks() {
        let b = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 0, 0, 3, 1];
        assert_eq!(units(&b), [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 0, 0, 3, 1]]);
    }

    #[test]
    fn the_index_points_at_the_first_picture() {
        let mut f = Film::new(16, 30);
        f.add(0, &[0, 0, 1, 0x67, 66, 0, 30, 0, 0, 1, 0x68, 9, 0, 0, 1, 0x65, 77, 78]);
        f.add(3, &[0, 0, 1, 0x41, 79]);
        let b = f.finish(5).unwrap();
        let at = b.windows(4).position(|w| w == b"stco").unwrap() + 12;
        let start = u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(b[start..], [0, 0, 0, 3, 0x65, 77, 78, 0, 0, 0, 2, 0x41, 79]);
        assert!(Film::new(16, 30).finish(5).is_none());
    }
}
