/// Which page of a list is shown.
#[derive(Default)]
pub struct Pager {
    page: usize,
}

pub fn page_count(items: usize, per_page: usize) -> usize {
    items.div_ceil(per_page.max(1)).max(1)
}

impl Pager {
    pub const fn page(&self) -> usize {
        self.page
    }

    /// The items of the current page, numbered from the top of the page.
    pub fn shown<'a, T>(&self, items: &'a [T], per_page: usize) -> impl Iterator<Item = (usize, &'a T)> {
        items.iter().skip(self.page * per_page).take(per_page).enumerate()
    }

    fn set(&mut self, page: usize) {
        self.page = page;
    }

    /// Keeps the page within `pages`, for a list that shrank.
    pub fn clamp(&mut self, pages: usize) {
        let page = self.page.min(pages.max(1) - 1);
        if page != self.page {
            self.set(page);
        }
    }

    /// Moves to `page`, kept within `pages`; returns whether it changed.
    pub fn go(&mut self, page: usize, pages: usize) -> bool {
        let page = page.min(pages.max(1) - 1);
        let changed = page != self.page;
        self.set(page);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_page_still_counts_and_an_empty_list_has_one_page() {
        assert_eq!(page_count(0, 7), 1);
        assert_eq!(page_count(7, 7), 1);
        assert_eq!(page_count(8, 7), 2);
        assert_eq!(page_count(15, 7), 3);
        assert_eq!(page_count(3, 0), 3, "a page holds at least one item");
    }

    #[test]
    fn a_shrinking_list_pulls_the_page_back() {
        let mut pager = Pager::default();
        pager.set(4);
        pager.clamp(3);
        assert_eq!(pager.page(), 2);
        pager.clamp(5);
        assert_eq!(pager.page(), 2, "a growing list keeps the page");
    }
}
