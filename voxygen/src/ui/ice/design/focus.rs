//! Keyboard focus across the controls of a screen
//! (docs/design/UI_DESIGN_SYSTEM.md, "Keyboard"). iced's text fields know when
//! they are focused, buttons do not: a screen lists its focusable controls in
//! reading order every frame, `FocusRing` moves through them with Tab /
//! Shift+Tab, and the screen draws the focused control with its focus style and
//! activates it on Enter or Space.

#[derive(Debug)]
pub struct FocusRing<T: Copy + PartialEq> {
    current: Option<T>,
    order: Vec<T>,
}

impl<T: Copy + PartialEq> Default for FocusRing<T> {
    fn default() -> Self {
        Self {
            current: None,
            order: Vec::new(),
        }
    }
}

impl<T: Copy + PartialEq> FocusRing<T> {
    pub fn current(&self) -> Option<T> { self.current }

    pub fn is(&self, target: T) -> bool { self.current == Some(target) }

    pub fn set(&mut self, target: Option<T>) { self.current = target; }

    /// The focusable controls of the current view, in reading order. Focus on a
    /// control that is gone is dropped.
    pub fn set_order(&mut self, order: Vec<T>) {
        if let Some(current) = self.current
            && !order.contains(&current)
        {
            self.current = None;
        }
        self.order = order;
    }

    /// Next (or previous) control; from no focus, the first (or last) one.
    pub fn step(&mut self, back: bool) -> Option<T> {
        if self.order.is_empty() {
            return None;
        }
        let len = self.order.len();
        let next = match self
            .current
            .and_then(|c| self.order.iter().position(|t| *t == c))
        {
            Some(i) if back => (i + len - 1) % len,
            Some(i) => (i + 1) % len,
            None if back => len - 1,
            None => 0,
        };
        self.current = Some(self.order[next]);
        self.current
    }
}
