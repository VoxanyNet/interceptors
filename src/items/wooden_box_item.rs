use std::{path::PathBuf, str::FromStr};

use macroquad::math::Vec2;
use serde::{Deserialize, Serialize};

use crate::{draw_preview, items::{Item, item_save::ItemSave}};

pub struct WoodenBoxItem {
    pub contents: Vec<Box<dyn Item>>,
}

impl PartialEq for WoodenBoxItem {
    fn eq(&self, other: &Self) -> bool {

        for (index, item) in self.contents.iter().enumerate() {
            
            // other wooden box must have an item in the same slot, short circuit
            let Some(other_item) = other.contents.get(index) else {
                return false
            };

            if item.same(other_item.as_ref()) {
                // item is the same as the other item, check the next one
                continue;

            } else {
                // items are not the same, short circuit
                return false
            }
        }

        // all items passed the check, this wooden box's contents are identical
        return true
    }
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

    fn clone_item(
        &self
    ) -> Box<dyn Item>
    {
        let cloned_contents: Vec<Box<dyn Item>> = self
            .contents
            .iter()
            .map(|item| item.clone_item())
            .collect();

        let cloned_wooden_box = WoodenBoxItem {
            contents: cloned_contents
        };

        Box::new(cloned_wooden_box)
        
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
        ctx: &mut crate::TickContext,
        size: f32,
        layer: u32,
        draw_pos: macroquad::prelude::Vec2,
        color: Option<macroquad::prelude::Color>,
        rotation: f32,
    ) {

        for (index, item) in self.contents.iter().enumerate() {
            
            let item_preview_draw_pos = Vec2 {
                x: draw_pos.x + (index as f32 * size),
                y: draw_pos.y - size,
            };

            let item_preview_size = size / 2.;
            
            item.draw_preview(ctx, item_preview_size, layer, item_preview_draw_pos, color, rotation);
        }

        draw_preview(ctx, size, draw_pos, color, rotation, &PathBuf::from_str("assets/box2.png").unwrap(), layer);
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

    fn same(&self, other: &dyn Item) -> bool {
        if let Some(other_concrete) = other.downcast_ref::<WoodenBoxItem>() {
            other_concrete == self
        } else {
            false
        }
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
