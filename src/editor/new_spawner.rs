use std::ops::Range;

use interceptors_lib::{DrawRectangleParameters, TextureLoader, TickContext, area::Area, button::Button, items::{Item, prop::prop_item::SimplePropItem::{self, WoodenBox}}, player::PlayerId, weapons::{smg::weapon::SMG, weapon::weapon::WeaponOwner}};
use macroquad::{color::{BLACK, GRAY, WHITE}, input::mouse_position, math::{self, Rect, Vec2}, ui::Drag::No, window::{screen_height, screen_width}};
use interceptors_lib::player::Facing;

pub struct NewSpawner {
    items: Vec<Box<dyn Item>>,
    items_index: usize,
    previous_screen_size: (f32, f32),
    buttons: Vec<Button>,
    changed_hovered: web_time::Instant
}

impl NewSpawner {

    pub fn new() -> Self {

        let mut items: Vec<Box<dyn Item>> = vec![
            Box::new(
                SimplePropItem::WoodenBox
            ),
            Box::new(
                SMG::new(
                    WeaponOwner::Player(PlayerId::new()), // need to make it so that weapons dont need owners
                    None, 
                    Facing::Left
                )
            )
        ];

        for x in 0..100 {
            items.push(Box::new(SimplePropItem::WoodenBox));
        }
        Self {
            items,
            items_index: 0,
            buttons: Vec::new(),
            previous_screen_size: (0., 0.),
            changed_hovered: web_time::Instant::now()
            
        }
    }

    pub fn tick(&mut self, area: &mut Area) {

        let current_screen_size = (screen_width(), screen_height());

        if current_screen_size != self.previous_screen_size {
            self.build_buttons();
        }

        for button in &mut self.buttons {
            button.update(mouse_position().into());

            if button.newly_hovered {
                self.changed_hovered = web_time::Instant::now();
            }
        }

        
        

        self.previous_screen_size = current_screen_size;
    } 
    pub fn draw(&self, ctx: &mut TickContext) { 
        self.draw_background(ctx);
        self.draw_items(ctx);
        
    }

    fn items_per_row(&self) -> usize {
        // right menu margin + right interal menu margin + left menu margin + left internal menu margin / 
        let available_x = screen_width() - (50. + 25. + 50. + 25.);
        let items_per_row = (available_x / 60.) as usize;
        
        items_per_row
    }

    fn rows(&self) -> usize {
        let available_y = screen_height() - (50. + 25. + 50. + 25.);
        let rows = (available_y / 60.) as usize;

        rows
    }

    fn build_buttons(&mut self)  {

        self.buttons.clear();

        let items_per_row = self.items_per_row();
        let rows = self.rows();

        for item_index in self.items_index..(self.items_index + (rows * items_per_row)) {
            if let Some(item) = self.items.get(item_index) {

                let row = item_index / items_per_row;

                let preview_pos = math::Vec2 {
                    x: 75. + (item_index % items_per_row) as f32 * 60.,
                    y: 75. + row as f32 * 60.,
                };

                self.buttons.push(
                    Button::new(
                        Rect::new(
                            preview_pos.x - 5., // each item has 5 pixels of margin on either side
                            preview_pos.y - 5., 
                            60., 
                            60.
                        ), 
                        None
                    )
                );
            } else {
                break;
            }
        }
    }

    fn draw_items(&self, ctx: &mut TickContext) {
    

        let items_per_row = self.items_per_row();
        let rows = self.rows();
        
    
        for item_index in self.items_index..(self.items_index + (rows * items_per_row)) {
            if let Some(item) = self.items.get(item_index) {

                let row = item_index / items_per_row;


                let preview_pos = math::Vec2 {
                    x: 75. + (item_index % items_per_row) as f32 * 60.,
                    y: 75. + row as f32 * 60.,
                };

                let button = self.buttons.get(item_index - self.items_index).unwrap();

                
                // let color = match button.hovered {
                //     true => WHITE,
                //     false => GRAY,
                
                
                item.draw_preview(ctx, 50., 1, preview_pos, None, 0.);
            } else {
                break;
            }
        }
    }

    fn draw_background(&self, ctx: &mut TickContext) {

        let mut color = GRAY;
        color.a = 0.5;
        ctx.add_draw_command(
            0, 
            DrawRectangleParameters {
                position: Vec2 {
                    x: 50.,
                    y: 50.,
                },
                size: Vec2 {
                    x: screen_width() - 100.,
                    y: screen_height() - 100.,
                },
                offset: None,
                rotation: None,
                color: Some(color),
            }.into()
        );
    }
}