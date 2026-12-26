//! Reads a few pieces of a file on the internet as if it was here, so a pack's list can be seen without fetching all of it.
use std::collections::HashMap;
use std::io::{Error, Read, Result, Seek, SeekFrom};

const BLOCK: u64 = 1 << 16;
/// Never more than 24 MB for one look
const MOST: usize = 384;

pub struct Far<F> {
    size: u64,
    at: u64,
    have: HashMap<u64, Vec<u8>>,
    /// Gives the bytes from the first to the last, both included
    get: F,
}
impl<F: Fn(u64, u64) -> std::result::Result<Vec<u8>, String> + Sync> Far<F> {
    pub fn new(size: u64, get: F) -> Self {
        let mut f = Far { size, at: 0, have: HashMap::new(), get };
        // the end of a zip says where its list of names is, so all of that can come at the same time
        let from = size.saturating_sub(BLOCK / 2);
        f.bring(from, size);
        let mut end = vec![0; (size - from) as usize];
        f.at = from;
        if f.read_exact(&mut end).is_ok() {
            if let Some(i) = end.windows(4).rposition(|w| w == b"PK\x05\x06").filter(|i| i + 20 <= end.len()) {
                let n = |i: usize| u32::from_le_bytes([end[i], end[i + 1], end[i + 2], end[i + 3]]) as u64;
                f.bring(n(i + 16).min(size), (n(i + 16) + n(i + 12)).min(size));
            }
        }
        f.at = 0;
        f
    }
    /// Fetches what is missing between two places. What fails is asked for again when it's read.
    fn bring(&mut self, from: u64, to: u64) {
        let mut l: Vec<(u64, Option<Vec<u8>>)> = (from / BLOCK..to.div_ceil(BLOCK)).filter(|n| !self.have.contains_key(n)).take(MOST - self.have.len().min(MOST)).map(|n| (n, None)).collect();
        super::each(&mut l, 6, |x| x.1 = self.piece(x.0).ok());
        self.have.extend(l.into_iter().filter_map(|(n, b)| Some((n, b?))));
    }
    fn piece(&self, n: u64) -> Result<Vec<u8>> {
        let (a, b) = (n * BLOCK, ((n + 1) * BLOCK).min(self.size) - 1);
        let l = (self.get)(a, b).map_err(Error::other)?;
        if l.len() as u64 != b - a + 1 {
            return Err(Error::other("a piece of the wrong size"));
        }
        Ok(l)
    }
}
impl<F: Fn(u64, u64) -> std::result::Result<Vec<u8>, String> + Sync> Read for Far<F> {
    fn read(&mut self, to: &mut [u8]) -> Result<usize> {
        if self.at >= self.size || to.is_empty() {
            return Ok(0);
        }
        let n = self.at / BLOCK;
        if !self.have.contains_key(&n) {
            if self.have.len() >= MOST {
                return Err(Error::other("too much to read"));
            }
            let l = self.piece(n)?;
            self.have.insert(n, l);
        }
        let from = &self.have[&n][(self.at % BLOCK) as usize..];
        let k = from.len().min(to.len());
        to[..k].copy_from_slice(&from[..k]);
        self.at += k as u64;
        Ok(k)
    }
}
impl<F> Seek for Far<F> {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = at.ok_or(Error::other("before the start"))?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::io::Write;

    #[test]
    fn reads_a_list_without_the_rest() {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let raw = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file("overrides/big", raw).unwrap();
        z.write_all(&vec![7; 5_000_000]).unwrap();
        z.start_file("manifest.json", raw).unwrap();
        z.write_all(b"{\"a\":1}").unwrap();
        let b = z.finish().unwrap().into_inner();
        let n = AtomicUsize::new(0);
        let far = Far::new(b.len() as u64, |x, y| { n.fetch_add(1, SeqCst); Ok(b[x as usize..=y as usize].to_vec()) });
        let mut t = String::new();
        zip::ZipArchive::new(far).unwrap().by_name("manifest.json").unwrap().read_to_string(&mut t).unwrap();
        assert!(t == "{\"a\":1}" && n.load(SeqCst) <= 3, "{} pieces", n.load(SeqCst));
        // a server that gives something else isn't believed
        assert!(zip::ZipArchive::new(Far::new(b.len() as u64, |_, _| Ok(vec![0; 9]))).is_err());
    }
}
