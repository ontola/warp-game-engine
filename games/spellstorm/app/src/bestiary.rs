//! A contact sheet of the actual game kits under a single raking light.
use crate::{kits::Kits, look::Look, office::cube};
use glam::{Affine3A, Quat, Vec3};
use render::{Camera, Scene};

pub fn camera() -> Camera {
    Camera {
        pos: Vec3::new(0., 16., 32.),
        target: Vec3::Y * 16.,
        fov_y: 2. * (5.0f32 / 32.).atan(),
        near: 0.1,
    }
}

pub fn build(
    scene: &mut Scene,
    kits: &Kits,
    look: &mut Look,
    phase: Option<f32>,
    rig: Option<&(body::Library, crate::rig::Clips)>,
) {
    let mat = scene.add_material(render::scene::Material {
        tint: [0.028, 0.031, 0.036],
        layer: -1,
        roughness: 1.,
        flags: render::scene::EMISSIVE,
        scale: 1.,
        metal: 0.,
    });
    let back = cube(scene, mat);
    scene.add_instance(
        back,
        Affine3A::from_scale_rotation_translation(
            Vec3::new(26., 15., 0.2),
            Quat::IDENTITY,
            Vec3::new(0., 16., -1.6),
        ),
    );
    scene.mark_no_shadow();
    let angle = Quat::from_rotation_x(0.18) * Quat::from_rotation_y(-0.43);
    for (i, key) in spellstorm::enemy::kinds()
        .iter()
        .filter(|k| k.key != "none")
        .map(|k| k.key)
        .chain(["wizard"])
        .enumerate()
    {
        let name = if key == "wizard" {
            key.into()
        } else {
            format!("enemy/{key}")
        };
        let Some(kit) = kits.kit(&name) else { continue };
        let pieces = if key == "wizard" {
            look.wizard(
                kits,
                scene,
                0,
                &crate::view::wizard_cloth([0.75, 0.2, 0.15]),
            )
        } else {
            look.pieces(kits, scene, &name)
        };
        let pose = (key == "wizard").then(|| {
            let actor = spellstorm::actor::Actor::new(0, Vec3::ZERO, 100., 0.3, 5.);
            let mut wizard = spellstorm::wizard::Wizard::default();
            wizard.aim_dir = Vec3::Z;
            wizard.staff_z = 0.18;
            crate::anim::WizardAnim::default().pose(kit, &actor, &wizard, Default::default(), 0.5)
        });
        let mut beat = crate::attacks::Beat::default();
        let bones = phase.and_then(|t| {
            let kind = spellstorm::enemy::kinds().iter().find(|k| k.key == key)?;
            beat.step(key, Some(t), true, 1. / 60.);
            let (lib, clips) = rig?;
            let b = crate::rig::bind(crate::rig::rig(key)?, kit, kits);
            let action = clips.action(lib, key, kind.attack);
            let mut transforms = b.pose(
                lib,
                &[body::Layer {
                    clip: action.wind,
                    t: action.wind_to * t,
                    looped: false,
                    w: 1.,
                }],
            );
            beat.skeleton(key, &b, &mut transforms);
            Some((b, transforms))
        });
        let model = |i| {
            if let Some(p) = &pose {
                return crate::anim::posed(kit, p, i);
            }
            let rest = kit.model_xf(i);
            if let Some((b, m)) = &bones {
                return m[b.bone_of[i] as usize] * rest;
            }
            if phase.is_some() {
                return beat.creature(key, i, rest.w_axis.truncate(), 0.) * rest;
            }
            rest
        };
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = -lo;
        for piece in &pieces {
            let xf = model(piece.node);
            for s in &kits.file.meshes[kit.nodes[piece.node].mesh.unwrap()].surfaces {
                for p in kits.f32s(s.positions).chunks_exact(3) {
                    let q = angle * xf.transform_point3(Vec3::from_slice(p));
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
            }
        }
        if pieces.is_empty() {
            continue;
        }
        let size = hi - lo;
        let scale = 1.74 / size.x.max(size.y).max(0.01);
        let centre = Vec3::new((i % 6) as f32 * 2. - 5., 20. - 2. * (i / 6) as f32, 0.);
        let at = Affine3A::from_scale_rotation_translation(
            Vec3::splat(scale),
            angle,
            centre - (lo + hi) * 0.5 * scale,
        );
        for piece in pieces {
            scene.add_instance(piece.mesh, at * crate::look::affine(model(piece.node)));
        }
        eprintln!("bestiary {} {key}", i + 1);
    }
}
