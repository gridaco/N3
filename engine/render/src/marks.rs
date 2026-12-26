/// Some places in a list, however long that is. One bit says whether a place is among them.
#[derive(Debug, Default)]
pub(crate) struct Marks {
    words: Vec<u64>,
}

impl Marks {
    pub fn add(&mut self, place: u32) {
        let word = place as usize / 64;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (place % 64);
    }

    /// Takes the last place out.
    pub fn take_last(&mut self) -> Option<u32> {
        while let Some(last) = self.words.last_mut() {
            if let Some(bit) = last.checked_ilog2() {
                *last &= !(1 << bit);
                return Some(64 * (self.words.len() as u32 - 1) + bit);
            }
            self.words.pop();
        }
        None
    }

    /// Takes all places out, in order.
    pub fn take_all(&mut self) -> Vec<u32> {
        let mut places = Vec::new();
        for (word, bits) in (0..).zip(&mut self.words) {
            let mut left = std::mem::take(bits);
            while left != 0 {
                places.push(64 * word + left.trailing_zeros());
                left &= left - 1;
            }
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOME: [u32; 7] = [700, 0, 63, 64, 700, 127, 5];

    #[test]
    fn places_come_in_order_and_once() {
        let mut marks = Marks::default();
        SOME.iter().for_each(|&place| marks.add(place));
        assert_eq!(marks.take_all(), [0, 5, 63, 64, 127, 700]);
        assert_eq!(marks.take_all(), []);
        marks.add(300);
        assert_eq!(marks.take_all(), [300]);
    }

    #[test]
    fn the_last_place_comes_first() {
        let mut marks = Marks::default();
        SOME.iter().for_each(|&place| marks.add(place));
        assert_eq!(marks.take_last(), Some(700));
        // More can come meanwhile.
        marks.add(100);
        marks.add(900);
        let all: Vec<u32> = std::iter::from_fn(|| marks.take_last()).collect();
        assert_eq!(all, [900, 127, 100, 64, 63, 5, 0]);
        assert_eq!(marks.take_all(), []);
    }
}
