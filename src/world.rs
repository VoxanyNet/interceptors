

use crate::{TickContext, area::Area};

pub struct World {
    pub areas: Vec<Area>
}

impl World {
    pub fn tick(&mut self, ctx: &mut TickContext) {
        for area in &mut self.areas {
            area.tick(ctx);
        }
    }

    pub fn empty() -> Self {
        Self {
            areas: Vec::new(),
        }
    }

    pub fn draw_hud(&self, ctx: &mut TickContext) {
        for area in &self.areas {
            area.draw_hud(ctx);
        }
    }

    pub fn draw(
        &mut self, 
        ctx: &mut TickContext
    ) {
        
        for area in &mut self.areas {
            area.draw(
                ctx
            )
        }
    } 
}