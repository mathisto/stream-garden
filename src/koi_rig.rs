//! The contract between the koi's motion (`koi.rs`) and their bodies (`koi_mesh.rs`).
//!
//! Each koi is one entity: its `Transform` places the fish (nose toward local +X, back toward
//! +Y), and it carries the skinned body mesh. Its children are a chain of `JOINTS` joints down
//! the spine, head first, each the child of the one before. The motion side bends the chain
//! by setting each joint's local rotation (a yaw about local Y for the swimming wave and for
//! turns; a little pitch is allowed); the body side weights every vertex to the joints by its
//! position along the spine (`skin_weights`). At rest every joint's rotation is identity.

use bevy::{mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};

/// Nose to the tips of the tail lobes, meters, for a koi of scale 1 (the koi entity's
/// `Transform::scale`, which `koi::swim` sets from the fish's size).
pub const KOI_LENGTH: f32 = 0.36;
/// The snout's x in the koi's frame; the tail lobes end near `SNOUT_X - KOI_LENGTH`.
pub const SNOUT_X: f32 = 0.16;
pub const JOINTS: usize = 8;
/// Each joint's x in the koi's frame at rest, head first: the head is rigid ahead of joint 0;
/// joint 6 is at the caudal peduncle and joint 7 at the root of the tail fin.
pub const JOINT_X: [f32; JOINTS] = [0.08, 0.04, 0.0, -0.04, -0.08, -0.115, -0.15, -0.175];

/// The fish: which variety and a seed for its own pattern.
#[derive(Component, Clone, Copy, Debug)]
pub struct KoiVariety {
    /// Index into the varieties `koi_mesh.rs` knows (kohaku, yamabuki, sanke, showa, chagoi...).
    pub pattern: usize,
    pub seed: u32,
}

/// The joint entities, head first. Inserted by `spawn_joints`; the body is dressed onto the
/// koi when this appears (`koi_mesh::dress_koi`).
#[derive(Component, Clone, Copy)]
pub struct KoiJoints(pub [Entity; JOINTS]);

/// Spawns the joint chain under `koi` at rest and records it on the koi.
pub fn spawn_joints(commands: &mut Commands, koi: Entity) -> [Entity; JOINTS] {
    let mut joints = [Entity::PLACEHOLDER; JOINTS];
    let mut parent = koi;
    let mut prev_x = 0.0;
    for (n, &x) in JOINT_X.iter().enumerate() {
        let j = commands
            .spawn((
                Transform::from_xyz(x - prev_x, 0.0, 0.0),
                Visibility::Inherited,
                Name::new("koi joint"),
            ))
            .id();
        commands.entity(parent).add_child(j);
        joints[n] = j;
        parent = j;
        prev_x = x;
    }
    commands.entity(koi).insert(KoiJoints(joints));
    joints
}

/// The joints' inverse bind poses: each joint's rest frame is a pure translation along x.
pub fn inverse_bindposes() -> SkinnedMeshInverseBindposes {
    JOINT_X
        .iter()
        .map(|&x| Mat4::from_translation(Vec3::new(-x, 0.0, 0.0)))
        .collect::<Vec<_>>()
        .into()
}

/// Joint indices and weights for a vertex at `x` along the spine (koi frame, before scaling):
/// a linear blend between the two joints it lies between, rigid to the first joint ahead of
/// joint 0 and to the last behind it.
pub fn skin_weights(x: f32) -> ([u16; 4], [f32; 4]) {
    if x >= JOINT_X[0] {
        return ([0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
    }
    for n in 0..JOINTS - 1 {
        let (a, b) = (JOINT_X[n], JOINT_X[n + 1]);
        if x >= b {
            let w = (a - x) / (a - b);
            return ([n as u16, n as u16 + 1, 0, 0], [1.0 - w, w, 0.0, 0.0]);
        }
    }
    let last = JOINTS as u16 - 1;
    ([last, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_sum_to_one_and_run_head_to_tail() {
        let mut last = 0u16;
        let mut x = 0.2;
        while x > -0.25 {
            let (i, w) = skin_weights(x);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5, "x {x}");
            assert!(i[0] >= last, "joints step backward at x {x}");
            last = i[0];
            x -= 0.005;
        }
        assert_eq!(last as usize, JOINTS - 1);
    }
}
