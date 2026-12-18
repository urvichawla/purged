pub mod font {
    pub const DISPLAY: f32 = 32.0;
    pub const HERO: f32 = 32.0;
    pub const NUMBER: f32 = 32.0;
    pub const TITLE: f32 = 30.0;
    pub const STAT: f32 = 28.0;
    pub const LEAD: f32 = 20.0;
    pub const SECTION: f32 = 16.0;
    pub const HEADING: f32 = 16.0;
    pub const LABEL: f32 = 15.0;
    pub const BODY: f32 = 14.0;
    pub const DETAIL: f32 = 13.0;
    pub const META: f32 = 12.0;
    pub const CAPTION: f32 = 12.0;
}

pub mod weight {
    use gpui::FontWeight;

    pub const PAGE: FontWeight = FontWeight(600.0);
    pub const SECTION: FontWeight = FontWeight(600.0);
    pub const CARD: FontWeight = FontWeight(550.0);
    pub const NUMBER: FontWeight = FontWeight(600.0);
}

pub mod space {
    pub const HEADER_TOP: f32 = 28.0;
    pub const SECTION: f32 = 20.0;
    pub const CARD_X: f32 = 22.0;
    pub const CARD_Y: f32 = 20.0;
    pub const ROW_Y: f32 = 12.0;
}
