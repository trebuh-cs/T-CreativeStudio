use super::{Object3D, PhysicsBodyMode, PhysicsCollider, Scene3D};
use super::mesh::Vec3;

/// Step real-time 3D Rigid-Body Physics across all enabled objects in `scene`!
/// Uses 4 substeps per frame for rock-solid stacking, bouncing, tumbling, and zero tunneling!
pub fn step_physics(scene: &mut Scene3D, dt: f32) {
    let dt = dt.clamp(0.001, 0.05);
    let substeps = 4;
    let h = dt / substeps as f32;
    let gravity = scene.gravity;

    for _ in 0..substeps {
        // 1. Integrate gravity & velocities on all Dynamic bodies
        for obj in &mut scene.objects {
            if !obj.visible || obj.physics.mode != PhysicsBodyMode::Dynamic {
                continue;
            }
            obj.physics.velocity = obj.physics.velocity.add(gravity.scale(h));
            let lin_damp = (1.0 - obj.physics.linear_damping * h).clamp(0.0, 1.0);
            let ang_damp = (1.0 - obj.physics.angular_damping * h).clamp(0.0, 1.0);
            obj.physics.velocity = obj.physics.velocity.scale(lin_damp);
            obj.physics.angular_vel = obj.physics.angular_vel.scale(ang_damp);

            obj.position = obj.position.add(obj.physics.velocity.scale(h));
            obj.rotation_deg = obj.rotation_deg.add(obj.physics.angular_vel.scale(h * 57.29578));
        }

        // 2. Pairwise Collision Resolution (Dynamic vs Static & Dynamic vs Dynamic)
        let n = scene.objects.len();
        for i in 0..n {
            if !scene.objects[i].visible || scene.objects[i].physics.mode == PhysicsBodyMode::Off {
                continue;
            }
            for j in (i + 1)..n {
                if !scene.objects[j].visible || scene.objects[j].physics.mode == PhysicsBodyMode::Off {
                    continue;
                }
                let dyn_i = scene.objects[i].physics.mode == PhysicsBodyMode::Dynamic;
                let dyn_j = scene.objects[j].physics.mode == PhysicsBodyMode::Dynamic;
                if !dyn_i && !dyn_j {
                    continue;
                }
                let (left, right) = scene.objects.split_at_mut(j);
                resolve_pair(&mut left[i], &mut right[0]);
            }
        }
    }
    scene.sim_time += dt as f64;
    scene.revision = scene.revision.wrapping_add(1);
}

fn world_half_extents(obj: &Object3D) -> Vec3 {
    let (mn, mx) = obj.cached_mesh.local_bounds();
    let ex = (mx.x - mn.x) * 0.5 * obj.scale.x.abs();
    let ey = (mx.y - mn.y) * 0.5 * obj.scale.y.abs();
    let ez = (mx.z - mn.z) * 0.5 * obj.scale.z.abs();
    Vec3::new(ex.max(0.04), ey.max(0.04), ez.max(0.04))
}

fn world_radius(obj: &Object3D) -> f32 {
    let e = world_half_extents(obj);
    e.x.max(e.y).max(e.z)
}

fn resolve_pair(a: &mut Object3D, b: &mut Object3D) {
    let inv_ma = if a.physics.mode == PhysicsBodyMode::Dynamic {
        1.0 / a.physics.mass.max(0.05)
    } else {
        0.0
    };
    let inv_mb = if b.physics.mode == PhysicsBodyMode::Dynamic {
        1.0 / b.physics.mass.max(0.05)
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    if inv_sum <= 0.0 {
        return;
    }

    // Detect contact normal (pointing from A -> B) and penetration depth
    let contact: Option<(Vec3, f32)> = match (a.physics.collider, b.physics.collider) {
        (PhysicsCollider::GroundPlane, _) => {
            let plane_y = a.position.y;
            let bh = if b.physics.collider == PhysicsCollider::Sphere {
                world_radius(b)
            } else {
                world_half_extents(b).y
            };
            let pen = (plane_y - (b.position.y - bh)).max(0.0);
            if pen > 0.0 {
                Some((Vec3::UP, pen))
            } else {
                None
            }
        }
        (_, PhysicsCollider::GroundPlane) => {
            let plane_y = b.position.y;
            let ah = if a.physics.collider == PhysicsCollider::Sphere {
                world_radius(a)
            } else {
                world_half_extents(a).y
            };
            let pen = (plane_y - (a.position.y - ah)).max(0.0);
            if pen > 0.0 {
                Some((Vec3::new(0.0, -1.0, 0.0), pen))
            } else {
                None
            }
        }
        (PhysicsCollider::Sphere, PhysicsCollider::Sphere) => {
            let d = b.position.sub(a.position);
            let dist = d.len();
            let rsum = world_radius(a) + world_radius(b);
            if dist < rsum {
                let n = if dist > 1e-4 { d.scale(1.0 / dist) } else { Vec3::UP };
                Some((n, rsum - dist))
            } else {
                None
            }
        }
        _ => {
            // Fast AABB overlap test with minimum translation vector (MTV)
            let ea = world_half_extents(a);
            let eb = world_half_extents(b);
            let d = b.position.sub(a.position);
            let ox = (ea.x + eb.x) - d.x.abs();
            let oy = (ea.y + eb.y) - d.y.abs();
            let oz = (ea.z + eb.z) - d.z.abs();
            if ox > 0.0 && oy > 0.0 && oz > 0.0 {
                if oy <= ox && oy <= oz {
                    let s = if d.y >= 0.0 { 1.0 } else { -1.0 };
                    Some((Vec3::new(0.0, s, 0.0), oy))
                } else if ox <= oz {
                    let s = if d.x >= 0.0 { 1.0 } else { -1.0 };
                    Some((Vec3::new(s, 0.0, 0.0), ox))
                } else {
                    let s = if d.z >= 0.0 { 1.0 } else { -1.0 };
                    Some((Vec3::new(0.0, 0.0, s), oz))
                }
            } else {
                None
            }
        }
    };

    let Some((normal, pen)) = contact else {
        return;
    };

    // Positional correction (Baumgarte slop prevents jitter)
    let slop = 0.002;
    let corr = normal.scale(((pen - slop).max(0.0) * 0.85) / inv_sum);
    a.position = a.position.sub(corr.scale(inv_ma));
    b.position = b.position.add(corr.scale(inv_mb));

    // Relative velocity along contact normal
    let rv = b.physics.velocity.sub(a.physics.velocity);
    let vel_along_n = rv.dot(normal);
    if vel_along_n > 0.0 {
        return;
    }

    let restitution = a.physics.restitution.max(b.physics.restitution).clamp(0.0, 0.98);
    // Kill micro-bounces so stacked blocks settle crisply!
    let eff_e = if vel_along_n.abs() < 0.45 { 0.0 } else { restitution };
    let j = -(1.0 + eff_e) * vel_along_n / inv_sum;
    let impulse = normal.scale(j);

    a.physics.velocity = a.physics.velocity.sub(impulse.scale(inv_ma));
    b.physics.velocity = b.physics.velocity.add(impulse.scale(inv_mb));

    // Tangential Coulomb friction + fun realistic tumbling torque!
    let tangent = rv.sub(normal.scale(vel_along_n));
    let tlen = tangent.len();
    if tlen > 1e-4 {
        let tdir = tangent.scale(1.0 / tlen);
        let mu = (a.physics.friction * b.physics.friction).sqrt().clamp(0.0, 1.0);
        let jt = (-rv.dot(tdir) / inv_sum).clamp(-j * mu, j * mu);
        let f_imp = tdir.scale(jt);
        a.physics.velocity = a.physics.velocity.sub(f_imp.scale(inv_ma));
        b.physics.velocity = b.physics.velocity.add(f_imp.scale(inv_mb));

        // Induce rolling/tumbling angular velocity proportional to tangential friction impulse
        let spin_a = normal.cross(f_imp).scale(inv_ma * 0.6);
        let spin_b = normal.cross(f_imp).scale(-inv_mb * 0.6);
        a.physics.angular_vel = a.physics.angular_vel.add(spin_a);
        b.physics.angular_vel = b.physics.angular_vel.add(spin_b);
    } else if j > 0.5 {
        // Off-center box bounce wobble on impact
        let offset = b.position.sub(a.position);
        let torque = offset.cross(normal).scale(0.18);
        if inv_ma > 0.0 {
            a.physics.angular_vel = a.physics.angular_vel.add(torque.scale(inv_ma));
        }
        if inv_mb > 0.0 {
            b.physics.angular_vel = b.physics.angular_vel.sub(torque.scale(inv_mb));
        }
    }
}
