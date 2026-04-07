use pgfx::*;

vertex_struct!(
    pub struct SceneVertex {
        position: glam::Vec3,
        normal: glam::Vec3,
        color: LrgbaF32,
    }
);

pub struct Scene {
    pub vertexes: Vec<SceneVertex>,
    pub indexes: Vec<u32>,
}

pub fn build_scene() -> Scene {
    let mut s = Scene {
        vertexes: Vec::with_capacity(1024),
        indexes: Vec::with_capacity(1024),
    };

    // Add the grass plane
    {
        let (v, i) = shapes::Grid::new()
            .with_size([12.0; 2])
            .with_offset([-5.0, -5.0])
            .with_divisions([128; 2])
            .build();
        let idx0 = s.vertexes.len() as u32;
        for v in v {
            let cf = fastrand::f32() * 0.1 + 0.9; // Add some color variation to the grass
            s.vertexes.push(SceneVertex {
                position: glam::vec3(v.pos[0], 0.0, v.pos[1]),
                normal: glam::vec3(0.0, 1.0, 0.0),
                color: LrgbaF32::new(0.4 * cf, 0.8 * cf, 0.4 * cf, 1.0),
            });
        }
        s.indexes.extend(i.iter().map(|&i| i + idx0));
    }
    create_box(&mut s, glam::Vec3::ZERO);

    let mut taken = Vec::new();
    taken.push(glam::Vec3::ZERO);
    for _ in 0..15 {
        let x = fastrand::f32() * 10.0 - 5.0;
        let z = fastrand::f32() * 10.0 - 5.0;
        let pos = glam::vec3(x, 0.0, z);
        if taken.iter().any(|&p| (p - pos).length() < 1.0) {
            continue;
        }
        taken.push(pos);
        create_box(&mut s, pos);
    }

    s
}

fn create_box(s: &mut Scene, pos: glam::Vec3) {
    let facing = glam::vec3(
        fastrand::f32() * 2.0 - 1.0,
        0.0,
        fastrand::f32() * 2.0 - 1.0,
    )
    .normalize();

    // Offset above the ground plane
    let pos = pos + glam::vec3(0.0, 0.25, 0.0);

    let idx0 = s.vertexes.len() as u32;

    // Create a rotation from default forward direction (0, 0, 1) to facing direction
    let default_forward = glam::vec3(0.0, 0.0, 1.0);
    let rotation = glam::Quat::from_rotation_arc(default_forward, facing);

    let c = shapes::Cube::new().with_size(0.5);
    for v in c.vertex_iter() {
        let p = glam::Vec3::from(v.pos);
        let n = glam::Vec3::from(v.normal);

        s.vertexes.push(SceneVertex {
            position: (rotation * p) + pos,
            normal: rotation * n,
            color: LrgbaF32::new(1.0, 0.8, 0.6, 1.0),
        });
    }
    s.indexes.extend(c.index_iter(idx0));
}
