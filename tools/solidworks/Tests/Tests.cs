using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text.Json;
using Xunit;
using static Fieldlab.SolidWorks.Tests.Make;
using E = Fieldlab.SolidWorks.Tests.FakeEntity;

// The fakes keep one switch and one counter that all tests share.
[assembly: CollectionBehavior(DisableTestParallelization = true)]

namespace Fieldlab.SolidWorks.Tests
{
    static class Near
    {
        public static void Same(V want, V got, double by = 1e-6) => Assert.True((want - got).Length < by, "wanted " + want + ", got " + got);
        public static void Same(double[] want, double[] got, double by = 1e-6)
        {
            Assert.Equal(want.Length, got.Length);
            for (int i = 0; i < want.Length; i++) Assert.True(Math.Abs(want[i] - got[i]) < by, "[" + i + "] wanted " + want[i] + ", got " + got[i]);
        }
    }

    public class TransformTests
    {
        [Fact]
        public void The_first_row_is_where_the_parts_x_axis_points()
        {
            // A part turned a quarter turn left about Z and moved: SolidWorks' row vectors give
            // [1 0 0] R = [0 1 0]. Read transposed, the same numbers would turn it right.
            var f = Frame.FromArrayData(new double[] { 0, 1, 0, -1, 0, 0, 0, 0, 1, 0.5, 0.25, 0.125, 1, 0, 0, 0 });
            Near.Same(P(0.5, 1.25, 0.125), f.Move(X));
            Near.Same(X, f.MoveBack(f.Move(X)));
            Near.Same(new[] { 0, 0, Math.Sqrt(0.5), Math.Sqrt(0.5) }, f.Quaternion());
            Assert.True(f.Rigid);
        }

        [Theory]
        [InlineData(0, 30)] [InlineData(1, 170)] [InlineData(2, -135)] [InlineData(0, 180)] [InlineData(1, 180)] [InlineData(2, 180)] [InlineData(2, 0)]
        public void Quaternions_turn_points_the_same_way(int axis, double deg)
        {
            var f = Turned(new[] { X, Y, Z }[axis], deg, O);
            var q = f.Quaternion();
            var u = new V(q[0], q[1], q[2]);
            foreach (var p in new[] { P(1, 2, 3), P(-2, 0.5, 1) })
                Near.Same(f.Turn(p), p + (u.Cross(p) * q[3] + u.Cross(u.Cross(p))) * 2);
        }

        [Fact]
        public void A_mirrored_position_is_not_rigid() =>
            Assert.False(Frame.FromArrayData(new double[] { -1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0 }).Rigid);
    }

    public class MassTests
    {
        [Fact]
        public void Products_of_inertia_change_sign()
        {
            // Real SolidWorks output for one part, as recorded in xCAD's integration tests
            // (EvaluationTest.cs, MassPropertyPartFullTest): moments, then principal moments and axes.
            double[] l = { 0.00164893, 0.00133830, 0.00045888, 0.00133830, 0.00468398, 0.00000325, 0.00045888, 0.00000325, 0.00603085 };
            double[] p = { 0.00110545, 0.00516210, 0.00609621 };
            V[] a = { P(0.93305248, 0.34902187, 0.08715970), P(-0.33108391, 0.92790273, -0.17140585), P(-0.14070011, 0.13107348, 0.98133747) };
            double Sum(Func<V, double> f) => Enumerable.Range(0, 3).Sum(i => p[i] * f(a[i]));
            var want = new[] { Sum(v => v.X * v.X), Sum(v => v.Y * v.Y), Sum(v => v.Z * v.Z), Sum(v => v.X * v.Y), Sum(v => v.X * v.Z), Sum(v => v.Y * v.Z) };
            Near.Same(want, Reader.Inertia(l, 0.60125017), 2e-8);
        }

        [Fact]
        public void Moments_no_solid_could_have_are_dropped() => Assert.Null(Reader.Inertia(new double[] { 1, 0, 0, 0, 1, 0, 0, 0, 3 }, 1));

        static FakeDoc Two(FakeDoc part, Action<Placed> more = null) => Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true)
            .Add("P-1", part, Turned(Z, 90, P(1, 0, 0)), more);

        [Fact]
        public void Mass_centre_and_inertia_move_to_the_assembly_frame()
        {
            var part = Part("Plate", kg: 2);
            part.Mass.Centre = P(0.1, 0, 0.02);
            part.Mass.Tensor = new[] { 1e-3, 4e-3, 4.5e-3, 2e-4, 0, 0 };
            part.Info["Default|PartNo"] = " 217-1234 ";
            var c = Read(Two(part)).def.Components[1];
            Assert.Equal(2, c.Mass);
            Assert.Equal("217-1234", c.PartNumber);
            Assert.Equal("Plate", c.Name);
            Near.Same(P(1, 0.1, 0.02), c.Com.Value);
            // A quarter turn swaps x and y, and x y becomes -y x.
            Near.Same(new[] { 4e-3, 1e-3, 4.5e-3, -2e-4, 0, 0 }, c.Inertia);
        }

        [Fact]
        public void A_part_without_material_has_no_mass()
        {
            var (def, notes) = Read(Two(Part("Motor", "", 1, 1000)));
            Assert.Null(def.Components[1].Mass);
            Assert.Null(def.Components[1].Inertia);
            Assert.True(notes.Has("No material"));
        }

        [Fact]
        public void A_typed_mass_counts_without_material_but_its_moments_do_not()
        {
            var part = Part("Motor", "", 0.5, 1000);
            part.Mass.OverrideMass = true;
            var c = Read(Two(part)).def.Components[1];
            Assert.Equal(0.5, c.Mass);
            Assert.NotNull(c.Com);
            Assert.Null(c.Inertia);
            part.Mass.OverrideMomentsOfInertia = true;
            Assert.NotNull(Read(Two(part)).def.Components[1].Inertia);
        }

        [Fact]
        public void Another_configuration_is_weighed_in_the_assembly()
        {
            var part = Part("Tube", kg: 1);
            part.Mass.Centre = P(0.1, 0, 0);
            int before = FakeMass2.Used;
            var c = Read(Two(part, p => p.Configuration = "Long")).def.Components[1];
            Assert.Equal(before + 1, FakeMass2.Used);
            Assert.Equal(2, c.Mass);
            Near.Same(P(1, 0.1, 0), c.Com.Value); // already in the assembly frame: not moved twice
        }

        [Fact]
        public void Grams_are_noticed()
        {
            var (def, notes) = Read(Two(Part("Steel", "Steel", 1000, 7.8e6)));
            Assert.Null(def.Components[1].Mass);
            Assert.True(notes.Has("no material could have"));
        }

        [Fact]
        public void A_part_with_no_solids_does_not_stop_the_export()
        {
            var part = Part("Sketch"); part.Mass = null;
            var (def, notes) = Read(Two(part));
            Assert.Null(def.Components[1].Mass);
            Assert.True(notes.Has("could not give the mass"));
        }
    }

    public class JointTests
    {
        static readonly V Q = P(0.3, 0.1, 0.2);
        /// <summary>A fixed plate and one part, with the mates under test between them.</summary>
        static (Definition def, Notes notes, Mate mate) Pair(Action<FakeDoc> mates)
        {
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Part-1", Part("Part"), Turned(X, 20, Q));
            mates(top);
            var (def, notes) = Read(top);
            return (def, notes, def.Between("Part-1", "Base-1"));
        }
        static E B(E e) { e.On = "Base-1"; return e; }
        static E A(E e) { e.On = "Part-1"; return e; }

        [Fact]
        public void Concentric_alone_slides_and_turns()
        {
            var m = Pair(d => d.Mate("Concentric1", 1, A(E.Cylinder(null, Q, X)), B(E.Cylinder(null, Q + X * 0.4, -X)))).mate;
            Assert.Equal(MateKind.Cylindrical, m.Kind);
            Near.Same(X, m.Axis);
            Assert.True((m.Origin - Q).Cross(X).Length < 1e-9);
        }

        [Fact]
        public void Concentric_and_a_face_across_the_axis_is_a_hinge()
        {
            var m = Pair(d => d.Mate("Concentric1", 1, A(E.Cylinder(null, Q, Y)), B(E.Line(null, Q, Y))).Mate("Coincident1", 0, A(E.Plane(null, Q + X, Y)), B(E.Plane(null, Q - Z, -Y)))).mate;
            Assert.Equal(MateKind.Revolute, m.Kind);
            Near.Same(Y, m.Axis);
            Assert.True((m.Origin - Q).Cross(Y).Length < 1e-9);
            Assert.Equal("Concentric1 + Coincident1", m.Name);
            Assert.Null(m.Limits);
        }

        [Fact]
        public void A_flat_on_the_shaft_locks_it()
        {
            var m = Pair(d => d.Mate("C1", 1, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y))).Mate("F1", 0, A(E.Plane(null, Q, Y)), B(E.Plane(null, Q, Y)))
                .Mate("P1", 3, A(E.Plane(null, Q + Z, Z)), B(E.Plane(null, Q - Z, Z)))).mate;
            Assert.Equal(MateKind.Fastened, m.Kind);
        }

        [Fact]
        public void Lock_rotation_locks_it()
        {
            var m = Pair(d => d.Mate("C1", 1, new ConcentricData { LockRotation = true }, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y))).Mate("F1", 0, A(E.Plane(null, Q, Y)), B(E.Plane(null, Q, Y)))).mate;
            Assert.Equal(MateKind.Fastened, m.Kind);
        }

        [Fact]
        public void Two_holes_leave_only_the_slide()
        {
            var m = Pair(d => d.Mate("C1", 1, A(E.Cylinder(null, Q, Z)), B(E.Cylinder(null, Q, Z))).Mate("C2", 1, A(E.Cylinder(null, Q + X * 0.02, Z)), B(E.Cylinder(null, Q + X * 0.02, Z)))).mate;
            Assert.Equal(MateKind.Slider, m.Kind);
            Near.Same(Z, m.Axis);
        }

        [Fact]
        public void Two_planes_slide_and_three_hold()
        {
            void Two(FakeDoc d) => d.Mate("A", 0, A(E.Plane(null, Q, X)), B(E.Plane(null, Q, X))).Mate("B", 5, new DistanceData { Distance = 0.05 }, A(E.Plane(null, Q + Y * 0.05, Y)), B(E.Plane(null, Q, Y)));
            var m = Pair(Two).mate;
            Assert.Equal(MateKind.Slider, m.Kind);
            Near.Same(Z, m.Axis);
            Assert.Equal(MateKind.Fastened, Pair(d => { Two(d); d.Mate("C", 0, A(E.Plane(null, Q, Z)), B(E.Plane(null, Q, Z))); }).mate.Kind);
        }

        [Fact]
        public void Three_parallel_planes_do_not_hold()
        {
            // Counting mates would call this fastened; only the directions tell.
            var m = Pair(d => { for (int i = 0; i < 3; i++) d.Mate("A" + i, 0, A(E.Plane(null, Q + Y * i, X)), B(E.Plane(null, Q, X))); }).mate;
            Assert.Equal(MateKind.Planar, m.Kind);
            Near.Same(X, m.Axis);
        }

        [Fact]
        public void Other_joints()
        {
            var ball = Pair(d => d.Mate("S", 1, A(E.Sphere(null, Q)), B(E.Sphere(null, Q)))).mate;
            Assert.Equal(MateKind.Ball, ball.Kind);
            Near.Same(Q, ball.Origin);
            Assert.Equal(MateKind.Parallel, Pair(d => d.Mate("P", 3, A(E.Plane(null, Q, Z)), B(E.Plane(null, O, Z)))).mate.Kind);
            // A pin whose axis stays in a plane along the slot, with a face against the plate.
            var pin = Pair(d => d.Mate("L", 0, A(E.Line(null, Q, Z)), B(E.Plane(null, Q, Y))).Mate("F", 0, A(E.Plane(null, Q, Z)), B(E.Plane(null, Q, Z)))).mate;
            Assert.Equal(MateKind.PinSlot, pin.Kind);
            Near.Same(Z, pin.Axis);
            Assert.Equal(MateKind.Fastened, Pair(d => d.Mate("K", 16, A(E.Point(null, Q)), B(E.Point(null, O)))).mate.Kind);
        }

        [Fact]
        public void Hinge_and_width_mates()
        {
            E[] hinge = { A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y)), A(E.Plane(null, Q, Y)), B(E.Plane(null, Q, Y)) };
            Assert.Equal(MateKind.Revolute, Pair(d => d.Mate("H", 22, hinge)).mate.Kind);
            E[] width = { B(E.Plane(null, Q + Y * 0.1, Y)), B(E.Plane(null, Q - Y * 0.1, -Y)), A(E.Plane(null, Q + Y * 0.06, Y)), A(E.Plane(null, Q - Y * 0.06, -Y)) };
            var m = Pair(d => d.Mate("W", 11, new WidthData(), width).Mate("C", 1, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y)))).mate;
            Assert.Equal(MateKind.Revolute, m.Kind);
        }

        [Fact]
        public void Unclear_mates_are_fastened_and_named()
        {
            foreach (var type in new[] { 9, 15, 19, 21 }) // cam, path, universal joint, free slot
            {
                var (_, notes, m) = Pair(d => d.Mate("Odd1", type, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y))));
                Assert.Equal(MateKind.Fastened, m.Kind);
                Assert.Contains(notes.Names("motion was not clear"), n => n.Contains("Odd1"));
            }
        }

        [Fact]
        public void A_mate_the_parts_do_not_satisfy_is_not_believed()
        {
            var (_, notes, m) = Pair(d => d.Mate("Broken", 1, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q + X * 0.03, Y))));
            Assert.Equal(MateKind.Fastened, m.Kind);
            Assert.Contains(notes.Names("motion was not clear"), n => n.Contains("not satisfied"));
        }

        [Fact]
        public void Suppressed_mates_and_folders()
        {
            var (_, _, m) = Pair(d =>
            {
                d.Mate("C", 1, A(E.Cylinder(null, Q, Y)), B(E.Cylinder(null, Q, Y))).Mate("F", 0, A(E.Plane(null, Q, Y)), B(E.Plane(null, Q, Y))).Mate("Off", 16, A(E.Point(null, Q)), B(E.Point(null, Q)));
                d.Mates[2].Suppressed = true;
                var inside = d.Mates[1]; d.Mates.RemoveAt(1);
                d.Mates.Insert(0, new FakeFeature("Folder", "FtrFolder", null) { Children = new List<FakeFeature> { inside } });
            });
            Assert.Equal(MateKind.Revolute, m.Kind);
        }

        [Fact]
        public void A_shaft_held_by_two_brackets_turns_on_the_plate_they_are_bolted_to()
        {
            // Neither bracket alone makes a hinge: one gives the axis, the other the face. Both are solid with the base.
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true)
                .Add("Left-1", Part("Left"), At(0, 0.1, 0)).Add("Right-1", Part("Right"), At(0, -0.1, 0)).Add("Shaft-1", Part("Shaft"), Frame.Identity)
                .Mate("L1", 16, E.Point("Left-1", O), E.Point("Base-1", O)).Mate("L2", 16, E.Point("Right-1", O), E.Point("Left-1", O))
                .Mate("C", 1, E.Cylinder("Shaft-1", O, Y), E.Cylinder("Left-1", O, Y)).Mate("F", 0, E.Plane("Shaft-1", P(0, -0.1, 0), Y), E.Plane("Right-1", P(0, -0.1, 0), Y));
            var def = Read(top).def;
            Assert.Equal(new[] { MateKind.Fastened, MateKind.Fastened, MateKind.Revolute }, def.Mates.Select(m => m.Kind));
            Assert.Equal(def.Index("Shaft-1"), def.Mates[2].A);
        }

        [Fact]
        public void The_assembly_origin_is_an_absent_b()
        {
            var top = Assembly("top").Add("A-1", Part("A"), Frame.Identity)
                .Mate("X", 0, E.Plane(null, O, X), E.Plane("A-1", O, X)).Mate("Y", 0, E.Plane("A-1", O, Y), E.Plane(null, O, Y));
            var m = Assert.Single(Read(top).def.Mates);
            Assert.Equal((MateKind.Slider, 0, (int?)null), (m.Kind, m.A, m.B));
        }
    }

    public class LimitTests
    {
        static Mate Slide(double at, double min, double max, bool definition = true, bool swap = false)
        {
            // A carriage `at` above the base along Z, free only along Z, between min and max above it.
            E a = E.Plane("Part-1", P(0, 0, at), Z), b = E.Plane("Base-1", O, Z);
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Part-1", Part("Part"), At(0, 0, at))
                .Mate("X", 0, E.Plane("Part-1", O, X), E.Plane("Base-1", O, X)).Mate("Y", 0, E.Plane("Part-1", O, Y), E.Plane("Base-1", O, Y))
                .Mate("Travel", 5, definition ? new DistanceData { Distance = Math.Abs(at), MinimumDistance = min, MaximumDistance = max, IsAdvancedMate = true } : null, swap ? new[] { b, a } : new[] { a, b });
            if (!definition)
            {
                var mate = (FakeMate)top.Mates[2].Specific;
                mate.DisplayDimension = new FakeDisplayDimension(Math.Abs(at)); mate.MaximumVariation = max - Math.Abs(at); mate.MinimumVariation = min - Math.Abs(at);
            }
            var def = Read(top).def;
            var m = def.Between("Part-1", "Base-1");
            Assert.Equal(MateKind.Slider, m.Kind);
            Assert.Equal(def.Index("Part-1"), m.A);
            Near.Same(Z, m.Axis);
            return m;
        }

        [Fact]
        public void Distance_limits_are_travel_from_here()
        {
            Near.Same(new[] { -0.1, 0.6 }, Slide(0.3, 0.2, 0.9).Limits);
            Near.Same(new[] { -0.1, 0.6 }, Slide(0.3, 0.2, 0.9, swap: true).Limits);
            Near.Same(new[] { -0.1, 0.6 }, Slide(0.3, 0.2, 0.9, definition: false).Limits);
            // Below the base, more distance is further down.
            Near.Same(new[] { -0.6, 0.1 }, Slide(-0.3, 0.2, 0.9).Limits);
            Assert.Null(Slide(0, 0, 0.9).Limits); // touching: which way is open cannot be told
        }

        static double[] Turn(double at, double value, double min, double max, bool hinge = false)
        {
            // An arm hinged on Y. Its face normal is X turned by `at` about Y.
            V n = Turned(Y, at, O).X;
            double r = Math.PI / 180;
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Arm-1", Part("Arm"), Turned(Y, at, O));
            E a = E.Plane("Arm-1", O, n), b = E.Plane("Base-1", O, X);
            E[] pin = { E.Cylinder("Arm-1", O, Y), E.Cylinder("Base-1", O, Y) }, face = { E.Plane("Arm-1", O, Y), E.Plane("Base-1", O, Y) };
            if (hinge) top.Mate("Hinge", 22, new HingeData { AngleSelection = true, Angle = value * r, MinVal = min * r, MaxVal = max * r }, pin.Concat(face).Concat(new[] { a, b }).ToArray());
            else top.Mate("Pin", 1, pin).Mate("Face", 0, face).Mate("Limit", 6, new AngleData { Angle = value * r, MinimumAngle = min * r, MaximumAngle = max * r, IsAdvancedMate = true }, a, b);
            var m = Read(top).def.Between("Arm-1", "Base-1");
            Assert.Equal(MateKind.Revolute, m.Kind);
            Near.Same(Y, m.Axis);
            return m.Limits?.Select(x => x / r).ToArray();
        }

        [Fact]
        public void Angle_limits_follow_the_axis()
        {
            Near.Same(new[] { -30.0, 60 }, Turn(30, 30, 0, 90), 1e-4);
            Near.Same(new[] { -60.0, 30 }, Turn(-30, 30, 0, 90), 1e-4);
            // The dimension shows the supplement: a growing angle turns the arm back.
            Near.Same(new[] { 0.0, 60 }, Turn(30, 150, 90, 150), 1e-4);
            Near.Same(new[] { -30.0, 60 }, Turn(30, 30, 0, 90, hinge: true), 1e-4);
            Assert.Null(Turn(0, 0, 0, 90));
        }
    }

    public class SubassemblyTests
    {
        /// <summary>An intake: two plates bolted together, a roller turning between them, and a loose sticker.</summary>
        static FakeDoc Intake()
        {
            var a = Assembly("Intake");
            a.Add("Plate-1", Part("Plate"), Frame.Identity, p => p.Fixed = true).Add("Plate-2", Part("Plate"), At(0, 0.4, 0)).Add("Roller-1", Part("Roller"), At(0.1, 0, 0)).Add("Sticker-1", Part("Sticker"), At(0, 0, 0.1));
            return a.Mate("Lock1", 16, E.Point("Plate-2", O), E.Point("Plate-1", O))
                .Mate("Concentric1", 1, E.Cylinder("Roller-1", P(0.1, 0, 0), Y), E.Cylinder("Plate-1", P(0.1, 0, 0), Y))
                .Mate("Coincident1", 0, E.Plane("Roller-1", P(0.1, 0.4, 0), Y), E.Plane("Plate-2", P(0.1, 0.4, 0), Y));
        }

        [Fact]
        public void Joints_inside_a_rigid_subassembly_are_read_in_place()
        {
            var at = Turned(Z, 90, P(1, 0, 0.5));
            V World(double x, double y, double z) => at.Move(P(x, y, z));
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Intake-1", Intake(), at)
                // The hinge holds the intake by one plate and stops it with the other. It is one body.
                .Mate("Pivot", 1, E.Cylinder("Intake-1/Plate-1", World(0, 0, 0), at.Y), E.Cylinder("Base-1", World(0, 0, 0), at.Y))
                .Mate("Side", 0, E.Plane("Intake-1/Plate-2", World(0, 0.4, 0), at.Y), E.Plane("Base-1", World(0, 0.4, 0), at.Y));
            var (def, notes) = Read(top);
            var roller = def.Between("Intake-1/Roller-1", "Intake-1/Plate-1");
            Assert.Equal(MateKind.Revolute, roller.Kind);
            Near.Same(X, roller.Axis); // the intake's Y, along the assembly's X
            Near.Same(O, (roller.Origin - World(0.1, 0, 0)).Cross(X));
            Assert.StartsWith("Intake-1: ", roller.Name);
            var pivot = def.Between("Intake-1/Plate-1", "Base-1");
            Assert.Equal((MateKind.Revolute, "Pivot + Side"), (pivot.Kind, pivot.Name));
            // A rigid subassembly carries even the part nobody mated.
            Assert.Equal(MateKind.Fastened, def.Between("Intake-1/Sticker-1", "Intake-1/Plate-1").Kind);
            // Only what is fixed all the way up is fixed.
            Assert.False(def.Components[def.Index("Intake-1/Plate-1")].Fixed);
            Assert.True(def.Components[def.Index("Base-1")].Fixed);
            Assert.False(notes.Has("motion was not clear"));
        }

        [Fact]
        public void A_flexible_subassembly_is_read_as_it_is_posed_here()
        {
            // In its own file the arm lies along X. Here it has swung up by 90 degrees about Y.
            var lift = Assembly("Lift").Add("Post-1", Part("Post"), Frame.Identity, p => p.Fixed = true).Add("Arm-1", Part("Arm"), At(0, 0, 1)).Add("Claw-1", Part("Claw"), At(0.5, 0, 1))
                .Mate("Pin", 1, E.Cylinder("Arm-1", P(0, 0, 1), Y), E.Cylinder("Post-1", P(0, 0, 1), Y)).Mate("Face", 0, E.Plane("Arm-1", P(0, 0, 1), Y), E.Plane("Post-1", P(0, 0, 1), Y))
                .Mate("ClawPin", 1, E.Cylinder("Claw-1", P(0.5, 0, 1), Y), E.Cylinder("Arm-1", P(0.5, 0, 1), Y)).Mate("ClawFace", 0, E.Plane("Claw-1", P(0.5, 0, 1), Y), E.Plane("Arm-1", P(0.5, 0, 1), Y));
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true)
                .Add("Lift-1", lift, At(0, 0, 0.1), p => { p.Flexible = true; p.Posed["Arm-1"] = Turned(Y, -90, P(0, 0, 1)); p.Posed["Claw-1"] = At(0, 0, 1.5); })
                .Mate("L", 16, E.Point("Lift-1/Post-1", O), E.Point("Base-1", O));
            var def = Read(top).def;
            var claw = def.Between("Lift-1/Claw-1", "Lift-1/Arm-1");
            Assert.Equal(MateKind.Revolute, claw.Kind);
            Near.Same(P(0, claw.Origin.Y, 1.6), claw.Origin);
            Assert.Equal(MateKind.Revolute, def.Between("Lift-1/Arm-1", "Lift-1/Post-1").Kind);
            Assert.Equal(MateKind.Fastened, def.Between("Lift-1/Post-1", "Base-1").Kind);
        }

        [Fact]
        public void A_mate_to_the_subassembly_itself_lands_on_the_part_that_stands_for_it()
        {
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Intake-1", Intake(), Frame.Identity)
                .Mate("X", 0, E.Plane("Intake-1", O, X), E.Plane("Base-1", O, X)).Mate("Y", 0, E.Plane("Intake-1", O, Y), E.Plane("Base-1", O, Y));
            Assert.Equal(MateKind.Slider, Read(top).def.Between("Intake-1/Plate-1", "Base-1").Kind);
        }

        [Fact]
        public void Suppressed_and_envelope_components_are_left_out()
        {
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Old-1", Intake(), Frame.Identity, p => p.State = 0)
                .Add("Field-1", Part("Field"), Frame.Identity, p => p.Envelope = true).Add("Cover-1", Part("Cover"), Frame.Identity, p => p.Hidden = true)
                .Mate("L", 16, E.Point("Field-1", O), E.Point("Base-1", O)).Mate("L2", 16, E.Point("Old-1", O), E.Point("Base-1", O));
            var (def, notes) = Read(top);
            Assert.Equal(new[] { "Base-1", "Cover-1" }, def.Components.Select(c => c.Path.Last()));
            Assert.Empty(def.Mates);
            Assert.True(notes.Has("Hidden parts"));
            Assert.Contains("Cover-1", notes.Names("Not connected"));
        }

        [Fact]
        public void Mate_positions_given_per_part_are_recognized()
        {
            FakeEntity.PartFrame = true;
            try { Joints_inside_a_rigid_subassembly_are_read_in_place(); A_flexible_subassembly_is_read_as_it_is_posed_here(); }
            finally { FakeEntity.PartFrame = false; }
        }
    }

    public class RelationTests
    {
        static FakeDoc Shafts(V second)
        {
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true);
            foreach (var (n, at) in new[] { ("G-1", O), ("G-2", P(0.1, 0, 0)) })
            {
                var d = n == "G-1" ? Y : second;
                top.Add(n, Part("G"), new Frame(X, Y, Z, at)).Mate("C" + n, 1, E.Cylinder(n, at, d), E.Cylinder("Base-1", at, d)).Mate("F" + n, 0, E.Plane(n, at, d), E.Plane("Base-1", at, d));
            }
            return top;
        }

        [Fact]
        public void Gears_turn_against_each_other_and_belts_together()
        {
            foreach (var second in new[] { Y, -Y })
            {
                E[] on = { E.Circle("G-1", O, Y, 0.02), E.Circle("G-2", P(0.1, 0, 0), second, 0.08) };
                var gear = Assert.Single(Read(Shafts(second).Mate("Gear1", 10, new GearData { GearRatioNumerator = 20, GearRatioDenominator = 80 }, on)).def.Relations);
                Assert.Equal(RelationKind.Gear, gear.Kind);
                Assert.Equal(-0.25, gear.Ratio, 6);
                var belt = Assert.Single(Read(Shafts(second).Mate("Gear1", 10, new GearData { GearRatioNumerator = 20, GearRatioDenominator = 80, Reverse = true }, on)).def.Relations);
                Assert.Equal((RelationKind.Belt, 0.25), (belt.Kind, Math.Round(belt.Ratio, 6)));
                // Turns typed in instead of sizes: the picked circles show it.
                Assert.Equal(-0.25, Read(Shafts(second).Mate("Gear1", 10, new GearData { GearRatioNumerator = 4, GearRatioDenominator = 1 }, on)).def.Relations[0].Ratio, 6);
            }
        }

        [Fact]
        public void A_gear_mate_with_no_joint_under_it_is_reported()
        {
            var (def, notes) = Read(Shafts(Y).Mate("Gear1", 10, new GearData { GearRatioNumerator = 1, GearRatioDenominator = 1 }, E.Circle("G-1", P(0, 0, 0.5), Y, 0.02), E.Circle("G-2", P(0.1, 0, 0), Y, 0.02)));
            Assert.Empty(def.Relations);
            Assert.Contains("Gear1", notes.Names("ratio were not found"));
        }

        [Fact]
        public void A_rack_goes_where_the_pinions_edge_goes()
        {
            // Pinion about +Y at the origin, rack above it along X. Turning +Y moves the top edge toward +X.
            var top = Shafts(Y).Add("Rack-1", Part("Rack"), At(0, 0, 0.02))
                .Mate("R1", 0, E.Plane("Rack-1", P(0, 0, 0.02), Z), E.Plane("Base-1", P(0, 0, 0.02), Z)).Mate("R2", 0, E.Plane("Rack-1", O, Y), E.Plane("Base-1", O, Y))
                .Mate("Rack1", 13, new RackData { DiameterVal = 0.04 }, E.Line("Rack-1", P(0.3, 0, 0.02), -X), E.Cylinder("G-1", O, Y, 0.02));
            var def = Read(top).def;
            var r = Assert.Single(def.Relations);
            Assert.Equal((RelationKind.RackPinion, MateKind.Revolute, MateKind.Slider), (r.Kind, def.Mates[r.A].Kind, def.Mates[r.B].Kind));
            Assert.Equal(0.02, r.Ratio, 6);
            // The help names no unit. The same pinion given in millimetres, or as travel per turn, comes out the same.
            foreach (var data in new[] { new RackData { DiameterVal = 40 }, new RackData { DiameterVal = 40 * Math.PI, DiameterType = 1 } })
            {
                top.Mates.RemoveAt(top.Mates.Count - 1);
                top.Mate("Rack1", 13, data, E.Line("Rack-1", P(0.3, 0, 0.02), -X), E.Cylinder("G-1", O, Y, 0.02));
                Assert.Equal(0.02, Assert.Single(Read(top).def.Relations).Ratio, 6);
            }
        }

        [Fact]
        public void Screws_and_couplers()
        {
            var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Nut-1", Part("Nut"), Frame.Identity)
                .Mate("Screw1", 17, new ScrewData { RevolutionVal = 5, RevolutionType = 1 }, E.Cylinder("Nut-1", O, Z), E.Cylinder("Base-1", O, Z));
            var def = Read(top).def;
            Assert.Equal(MateKind.Cylindrical, def.Mates.Single().Kind);
            Assert.Equal((0, 0, 0.005 / (2 * Math.PI)), (def.Relations[0].A, def.Relations[0].B, def.Relations[0].Ratio));

            // The same thread as turns per length, in an inch document.
            top.Unit = 3;
            var data = new ScrewData { RevolutionVal = 5.08, RevolutionType = 0 };
            top.Mates.Clear();
            top.Mate("Screw1", 17, data, E.Cylinder("Nut-1", O, Z), E.Cylinder("Base-1", O, Z));
            Assert.Equal(0.005 / (2 * Math.PI), Read(top).def.Relations[0].Ratio, 12);
            // A unit nobody has heard of gives no ratio instead of a wrong one.
            top.Unit = 99;
            Assert.Empty(Read(top).def.Relations);

            var lift = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true);
            foreach (var n in new[] { "S-1", "S-2" })
                lift.Add(n, Part("S"), Frame.Identity).Mate("X" + n, 0, E.Plane(n, O, X), E.Plane("Base-1", O, X)).Mate("Y" + n, 0, E.Plane(n, O, Y), E.Plane("Base-1", O, Y));
            lift.Mate("Couple", 18, new CouplerData { CouplerRatioNumerator = 1, CouplerRatioDenominator = 2 }, E.Line("S-1", O, Z), E.Line("S-2", O, Z));
            var r = Assert.Single(Read(lift).def.Relations);
            Assert.Equal((RelationKind.Linear, 2.0), (r.Kind, r.Ratio));
        }
    }

    public class ExportTests
    {
        /// <summary>
        /// A small tank: a chassis, a gearbox pinion and wheel, a hinged arm with limits, an
        /// elevator carriage and an intake subassembly. Synthetic; also the fixture the Rust test reads.
        /// </summary>
        static FakeDoc Robot(string folder)
        {
            FakeDoc At2(FakeDoc d) { d.PathName = folder + Path.DirectorySeparatorChar + d.PathName.Substring(d.PathName.LastIndexOf('\\') + 1); return d; }
            var top = At2(Assembly("Robot \"Ω\""));
            var motor = Part("Motor", "", 0.5, 1000); motor.Mass.OverrideMass = true; motor.Info["|Part Number"] = "WCP-0940";
            top.Add("Chassis-1", Part("Chassis", kg: 20), Frame.Identity, p => p.Fixed = true).Add("Pinion-1", Part("Pinion", "4140 Steel", 0.1, 7850), At(0.1, 0, 0.1), p => p.State = 1)
                .Add("Wheel-1", Part("Wheel", "", 1, 1000), At(0.2, 0, 0.1)).Add("Arm-1", Part("Arm"), Turned(Y, 30, P(0, 0, 0.5))).Add("Motor-1", motor, At(0, 0.1, 0.1))
                .Add("Carriage-1", Part("Carriage"), At(0, 0.2, 0.3));
            foreach (var (n, x, z) in new[] { ("Pinion-1", 0.1, 0.1), ("Wheel-1", 0.2, 0.1), ("Arm-1", 0.0, 0.5) })
                top.Mate("Concentric " + n, 1, E.Cylinder(n, P(x, 0, z), Y), E.Cylinder("Chassis-1", P(x, 0.1, z), -Y)).Mate("Coincident " + n, 0, E.Plane(n, P(x, 0, z), Y), E.Plane("Chassis-1", P(0, 0, 0), Y));
            top.Mate("Gear1", 10, new GearData { GearRatioNumerator = 12, GearRatioDenominator = 60 }, E.Circle("Pinion-1", P(0.1, 0, 0.1), Y, 0.0125), E.Circle("Wheel-1", P(0.2, 0, 0.1), Y, 0.0625));
            top.Mate("LimitAngle1", 6, new AngleData { Angle = Math.PI / 6, MinimumAngle = 0, MaximumAngle = Math.PI / 2, IsAdvancedMate = true }, E.Plane("Arm-1", P(0, 0, 0.5), Turned(Y, 30, O).X), E.Plane("Chassis-1", O, X));
            top.Mate("Lock1", 16, E.Point("Motor-1", O), E.Point("Chassis-1", O));
            top.Mate("Rail1", 0, E.Plane("Carriage-1", O, X), E.Plane("Chassis-1", O, X)).Mate("Rail2", 0, E.Plane("Carriage-1", P(0, 0.2, 0), Y), E.Plane("Chassis-1", P(0, 0.2, 0), Y))
                .Mate("LimitDistance1", 5, new DistanceData { Distance = 0.3, MinimumDistance = 0.1, MaximumDistance = 0.8, IsAdvancedMate = true }, E.Plane("Carriage-1", P(0, 0.2, 0.3), Z), E.Plane("Chassis-1", O, Z));
            top.OtherFeatures.Add(new FakeFeature("Belt1", "Belt", null));
            top.App = new FakeApp { ActiveDoc = top };
            return top;
        }
        static string Fresh() => Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-test-" + Guid.NewGuid().ToString("N"))).FullName;

        [Fact]
        public void The_whole_export()
        {
            var folder = Fresh();
            var top = Robot(folder);
            var said = new List<string>();
            var file = Exporter.Run(top.App, null, said.Add);
            Assert.Equal(folder, Path.GetDirectoryName(file));
            Assert.EndsWith(Exporter.Extension, file);
            Assert.Equal(new[] { file }, Directory.GetFiles(folder)); // nothing else written, nothing left over
            string json;
            using (var zip = ZipFile.OpenRead(file))
            {
                Assert.Equal(new[] { "robot.json", "robot.step" }, zip.Entries.Select(e => e.FullName));
                using (var r = new StreamReader(zip.GetEntry("robot.json").Open())) json = r.ReadToEnd();
                using (var r = new StreamReader(zip.GetEntry("robot.step").Open())) Assert.StartsWith("ISO-10303-21", r.ReadToEnd());
            }
            // STEP was written once as AP214, outside the user's folder, and the setting put back.
            Assert.Equal(new[] { 214 }, top.App.StepApAtSave);
            Assert.Equal(203, top.App.Integers[75]);
            Assert.DoesNotContain(folder, Assert.Single(top.Saved));
            Assert.False(File.Exists(top.Saved[0]));
            // The lightweight part was loaded, read and put back.
            Assert.Equal(1, top.Resolved);
            Assert.Equal(1, top.Components().Single(c => c.Name2 == "Pinion-1").State);

            var root = JsonDocument.Parse(json).RootElement;
            Assert.Equal("SolidWorks", root.GetProperty("source").GetProperty("kind").GetString());
            Assert.Equal("Robot \"Ω\"", root.GetProperty("source").GetProperty("name").GetString());
            Assert.DoesNotContain("cad", json); // no local path gets out
            Assert.DoesNotContain(folder, json);
            Assert.Equal(6, root.GetProperty("components").GetArrayLength());
            Assert.Contains(said, l => l.Contains("6 parts (5 with a mass"));
            Assert.Contains(said, l => l.Contains("Belt and chain"));

            // tests/solidworks_definition.rs reads this same text with the app's own type.
            var fixture = Path.Combine(Repository(), "tests", "fixtures", "solidworks", "robot.json");
            if (Environment.GetEnvironmentVariable("FIELDLAB_WRITE_FIXTURE") == "1") { Directory.CreateDirectory(Path.GetDirectoryName(fixture)); File.WriteAllText(fixture, json + "\n"); }
            Assert.Equal(File.ReadAllText(fixture).Replace("\r\n", "\n").TrimEnd(), json);
            // Exporting again replaces the file.
            Assert.Equal(file, Exporter.Run(top.App, null, said.Add));
        }
        static string Repository() { var d = AppContext.BaseDirectory; while (!File.Exists(Path.Combine(d, "Cargo.toml"))) d = Path.GetDirectoryName(d) ?? throw new DirectoryNotFoundException(); return d; }

        [Fact]
        public void Every_failure_has_its_own_code()
        {
            var folder = Fresh();
            int Code(FakeApp app, string output = null) { try { Exporter.Run(app, output, _ => { }); return 0; } catch (ExportError e) { Assert.StartsWith("E_", e.Message); return e.Exit; } }
            Assert.Equal(Exporter.NoAssembly, Code(new FakeApp()));
            Assert.Equal(Exporter.NoAssembly, Code(new FakeApp { ActiveDoc = Part("Plate") }));
            Assert.Equal(Exporter.Empty, Code(new FakeApp { ActiveDoc = new FakeDoc(folder + "/Empty.SLDASM") }));
            var top = Robot(folder); top.SaveFails = true;
            Assert.Equal(Exporter.StepFailed, Code(top.App));
            Assert.Equal(203, top.App.Integers[75]);
            Assert.Equal(1, top.Components().Single(c => c.Name2 == "Pinion-1").State);
            Assert.Equal(Exporter.NotWritten, Code(Robot(folder).App, Path.Combine(folder, "missing", "a.fieldlab-robot")));
            Assert.Empty(Directory.GetFiles(folder));
        }

        [Fact]
        public void Step_settings_that_would_lose_the_shapes_are_set_and_put_back()
        {
            var top = Robot(Fresh()); top.App.Integers[142] = 1; top.App.SeparateFiles = true;
            Exporter.Run(top.App, null, _ => { });
            Assert.Equal((0, false), Assert.Single(top.App.StepAtSave));
            Assert.Equal((1, true), (top.App.Integers[142], top.App.SeparateFiles));
            top.SaveFails = true;
            Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, _ => { }));
            Assert.Equal((1, true), (top.App.Integers[142], top.App.SeparateFiles));
            // An older SolidWorks does not know the second setting.
            var old = Robot(Fresh()); old.App.NoSeparateFiles = true;
            Exporter.Run(old.App, null, _ => { });
        }

        [Fact]
        public void Parts_that_stay_loaded_are_mentioned()
        {
            var top = Robot(Fresh()); top.Components().Single(c => c.Name2 == "Pinion-1").Stuck = true;
            var said = new List<string>();
            Exporter.Run(top.App, null, said.Add);
            Assert.Contains(said, l => l.Contains("still loaded"));
        }

        [Fact]
        public void The_user_is_told_when_solidworks_marks_the_file_changed()
        {
            var top = Robot(Fresh()); top.DirtyAfterSave = true; top.OutputCoordinates = "Coordinate System1";
            var said = new List<string>();
            Exporter.Run(top.App, null, said.Add);
            Assert.Contains(said, l => l.Contains("You do not have to"));
            Assert.Contains(said, l => l.Contains("Coordinate System1"));
        }

        [Fact]
        public void Numbers_do_not_follow_the_computers_language()
        {
            var was = System.Globalization.CultureInfo.CurrentCulture;
            try
            {
                System.Globalization.CultureInfo.CurrentCulture = new System.Globalization.CultureInfo("de-DE");
                Assert.Equal("[0.5,-1.25E-05,0,1000000]", new Json().Numbers(new[] { 0.5, -1.25e-5, 1e-20, 1e6 }).ToString());
                Assert.Throws<ArithmeticException>(() => new Json().Number(double.NaN));
                Assert.Equal("\"a\\\"\\\\\\u000aé\"", new Json().Text("a\"\\\né").ToString());
            }
            finally { System.Globalization.CultureInfo.CurrentCulture = was; }
        }
    }
}
