use crate::{
    ClientId,
    area::{AreaId, AreaSave},
    base_prop::{
        DissolveProp, NewProp, PropPositionUpdate, PropUpdateOwner, PropVelocityUpdate,
        RemovePropUpdate, SetPropVoxel, StupidDissolvedPixelVelocityUpdate, UpdatePropVoxels,
    },
    bullet_trail::SpawnBulletTrail,
    dropped_item::{DroppedItemVelocityUpdate, NewDroppedItemUpdate, RemoveDroppedItemUpdate},
    enemy::{
        EnemyDespawnUpdate, EnemyHealthUpdate, EnemyItemUpdate, EnemyPositionUpdate,
        EnemyVelocityUpdate, NewEnemyUpdate,
    },
    player::{
        ActiveItemSlotUpdate, ItemSlotQuantityUpdate, ItemSlotUpdate, NewPlayer,
        PlayerCursorUpdate, PlayerFacingUpdate, PlayerHealthUpdate, PlayerId, PlayerPositionUpdate,
        PlayerVelocityUpdate,
    },
    uuid_u64,
};
use derive_more::From;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, From, Clone)]
pub enum NetworkPacket {
    Ping(Ping),
    LoadArea(LoadArea),
    PropVelocityUpdate(PropVelocityUpdate),
    PropUpdateOwner(PropUpdateOwner),
    NewProp(NewProp),
    PlayerVelocityUpdate(PlayerVelocityUpdate),
    NewPlayer(NewPlayer),
    PlayerCursorUpdate(PlayerCursorUpdate),
    PlayerFacingUpdate(PlayerFacingUpdate),
    SpawnBulletTrail(SpawnBulletTrail),
    PlayerPositionUpdate(PlayerPositionUpdate),
    PropPositionUpdate(PropPositionUpdate),
    RemovePropUpdate(RemovePropUpdate),
    DissolveProp(DissolveProp),
    DroppedItemVelocityUpdate(DroppedItemVelocityUpdate),
    NewDroppedItemUpdate(NewDroppedItemUpdate),
    RemoveDroppedItemUpdate(RemoveDroppedItemUpdate),
    ItemSlotQuantityUpdate(ItemSlotQuantityUpdate),
    ActiveItemSlotUpdate(ActiveItemSlotUpdate),
    ItemSlotUpdate(ItemSlotUpdate),
    NewEnemyUpdate(NewEnemyUpdate),
    EnemyVelocityUpdate(EnemyVelocityUpdate),
    EnemyPositionUpdate(EnemyPositionUpdate),
    EnemyWeaponUpdate(EnemyItemUpdate),
    EnemyDespawnUpdate(EnemyDespawnUpdate),
    PlayerHealthUpdate(PlayerHealthUpdate),
    EnemyHealthUpdate(EnemyHealthUpdate),
    MasterUpdate(MasterUpdate),
    PlayerDespawnUpdate(PlayerDespawnUpdate),
    StupidDissolvedPixelVelocityUpdate(StupidDissolvedPixelVelocityUpdate),
    UpdatePropVoxels(UpdatePropVoxels),
    SetPropVoxel(SetPropVoxel),
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct PlayerDespawnUpdate {
    pub area_id: AreaId,
    pub player_id: PlayerId,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct MasterUpdate {
    pub area_id: AreaId,
    pub master: ClientId,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Ping {
    pub id: u64,
}

impl Ping {
    pub fn new() -> Self {
        Self { id: uuid_u64() }
    }

    pub fn new_with_id(id: u64) -> Self {
        Self { id }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct LoadArea {
    pub area: AreaSave,
    pub id: AreaId,
}

// Option for prop id in save only, must be actual id when loaded into game, None when needs to be set yourself
