use serde::{Deserialize, Serialize};

use crate::items::{Item, item_save::ItemSave};

pub struct WoodenBoxItem {
    pub contents: Vec<Box<dyn Item>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct WoodenBoxItemSave {
    pub contents: Vec<Box<dyn ItemSave>>,
}

#[typetag::serde]
impl ItemSave for WoodenBoxItemSave {
    fn load(&self) -> Box<dyn Item> {
        let contents: Vec<Box<dyn Item>> = self
            .contents
            .iter()
            .map(|item_save| item_save.load())
            .collect();

        Box::new(WoodenBoxItem { contents })
    }
}

impl Item for WoodenBoxItem {
    fn stackable(&self) -> bool {
        false
    }

    fn save(&self, space: &crate::space::Space) -> Box<dyn ItemSave> {
        let contents_save: Vec<Box<dyn ItemSave>> =
            self.contents.iter().map(|item| item.save(space)).collect();

        Box::new(WoodenBoxItemSave {
            contents: contents_save,
        })
    }

    fn draw_preview(
        &self,
        _ctx: &mut crate::TickContext,
        _size: f32,
        _layer: u32,
        _draw_pos: macroquad::prelude::Vec2,
        _color: Option<macroquad::prelude::Color>,
        _rotation: f32,
    ) {
        todo!()
    }

    fn use_released(
        &mut self,
        _ctx: &mut crate::TickContext,
        _area_context: &mut crate::area::AreaContext,
        _weapon_owner_context: &mut crate::weapons::ItemOwnerContext,
    ) -> super::ConsumedStatus {
        todo!()
    }

    fn use_hold(
        &mut self,
        _ctx: &mut crate::TickContext,
        _area_context: &mut crate::area::AreaContext,
        _weapon_owner_context: &mut crate::weapons::ItemOwnerContext,
    ) -> super::ConsumedStatus {
        todo!()
    }

    fn same(&self, _other: &dyn Item) -> bool {
        todo!()
    }

    fn as_weapon(&self) -> Option<&dyn crate::weapons::Weapon> {
        todo!()
    }

    fn as_weapon_mut(&mut self) -> Option<&mut dyn crate::weapons::Weapon> {
        todo!()
    }

    fn get_preview_resolution(
        &self,
        _textures: &crate::texture_loader::ClientTextureLoader,
        _size: f32,
    ) -> macroquad::prelude::Vec2 {
        todo!()
    }

    fn draw_active(&self, _tick_context: &mut crate::TickContext, _space: &crate::space::Space) {
        todo!()
    }

    fn name(&self) -> String {
        todo!()
    }

    fn equip(
        &mut self,
        _ctx: &mut crate::TickContext,
        _area_context: &mut crate::area::AreaContext,
        _player_context: &mut crate::player::PlayerContext,
    ) {
        todo!()
    }

    fn unequip(
        &mut self,
        _ctx: &mut crate::TickContext,
        _area_context: &mut crate::area::AreaContext,
        _player_context: &mut crate::player::PlayerContext,
    ) {
        todo!()
    }

    fn tick(
        &mut self,
        _ctx: &mut crate::TickContext,
        _area_context: &mut crate::area::AreaContext,
        _player_context: &mut crate::player::PlayerContext,
    ) {
        todo!()
    }
}
