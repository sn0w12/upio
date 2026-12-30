use crate::style::{self, Screen};

pub trait Component {
    fn render(&self, screen: Screen) -> Vec<String>;

    fn print(&self) {
        let screen = style::screen();
        for line in self.render(screen) {
            println!("{}", line.trim_end());
        }
    }
}

impl<T: Component + ?Sized> Component for &T {
    fn render(&self, screen: Screen) -> Vec<String> {
        (**self).render(screen)
    }
}
