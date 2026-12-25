#[derive(Clone, Copy, Debug)]
pub struct Offsets {
    pub image_name: &'static str,
    pub game_state: u64,
    pub player_list: u64,
    pub player_count: u64,
    pub player_stride: u64,
    pub player_pos: u64,
    pub player_health: u64,
    pub player_name: u64,
    pub view_matrix: u64,
    pub camera_pos: u64,
}

pub const OFFSETS: Offsets = Offsets {
    image_name: "RobloxPlayer",
    game_state: 0x0,
    player_list: 0x0,
    player_count: 0x0,
    player_stride: 0x0,
    player_pos: 0x0,
    player_health: 0x0,
    player_name: 0x0,
    view_matrix: 0x0,
    camera_pos: 0x0,
};

impl Offsets {
    pub fn is_filled(&self) -> bool {
        self.game_state != 0 && self.player_list != 0 && self.player_stride != 0
    }
}
