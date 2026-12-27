using System;
using System.Collections.Generic;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    // swconst.swMateType_e and swMateEntity2ReferenceType_e, value for value (swconst type library,
    // SolidWorks 2026). IMateEntity2.ReferenceType uses the second; ReferenceType2 is a selection type.
    public enum SwMate
    {
        Coincident = 0, Concentric = 1, Perpendicular = 2, Parallel = 3, Tangent = 4, Distance = 5, Angle = 6,
        Unknown = 7, Symmetric = 8, CamFollower = 9, Gear = 10, Width = 11, LockToSketch = 12, RackPinion = 13,
        Path = 15, Lock = 16, Screw = 17, LinearCoupler = 18, UniversalJoint = 19, Coordinate = 20, Slot = 21,
        Hinge = 22, Slider = 23, ProfileCenter = 24, Magnetic = 25,
        /// <summary>Not a SolidWorks number: an in-place mate, which has its own interface.</summary>
        InPlace = -1
    }
    public enum SwEntity { Point = 0, Line = 1, Circle = 2, Plane = 3, Cylinder = 4, Sphere = 5, Set = 6, Cone = 7, Other = 13 }

    public sealed class Entity
    {
        /// <summary>Component names down to what the mate names, joined by '/'. Null: the assembly's own planes, axes or origin.</summary>
        public string Component;
        public SwEntity Type;
        public V Point, Direction;
        public double Radius;

        public bool IsPoint => Type == SwEntity.Point || Type == SwEntity.Sphere;
        public bool IsAxis => Type == SwEntity.Line || Type == SwEntity.Circle || Type == SwEntity.Cylinder || Type == SwEntity.Cone;
        public bool IsPlane => Type == SwEntity.Plane;
        public bool Known => IsPoint || ((IsAxis || IsPlane) && Direction.Length > 0.5);
        public Entity Placed(Frame f) => new Entity { Component = Component, Type = Type, Point = f.Move(Point), Direction = f.Turn(Direction), Radius = Radius };
        public Entity As(SwEntity t) => new Entity { Component = Component, Type = t, Point = Point, Direction = Direction, Radius = Radius };
    }

    /// <summary>One SolidWorks mate as read, before any meaning is attached.</summary>
    public sealed class RawMate
    {
        public string Name;
        public SwMate Type;
        public List<Entity> Entities = new List<Entity>();
        public bool AntiAligned;
        public bool LockRotation;
        /// <summary>A limit mate, and its dimension now, least and greatest (m or rad), where SolidWorks gave them.</summary>
        public bool Limited;
        public double? Value, Min, Max;
        /// <summary>Slot, width: swSlotMateConstraintOptions_e, swMateWidthOptions_e. Rack and screw: which way Amount is given.</summary>
        public int? Option;
        /// <summary>Gear and coupler ratio, or the rack diameter or screw amount in Numerator.</summary>
        public double? Numerator, Denominator;
        public bool Reverse;
        public RawMate Copy() => (RawMate)MemberwiseClone();
    }

    /// <summary>
    /// What a mate forbids, as rows J with J (w, v) = 0 for the small motion of side A against side
    /// B: turning at w while the body point at `about` moves at v. Lengths are in units of `Scale`, so
    /// a lever arm of 100 mm weighs the same as a turn.
    /// </summary>
    public sealed class Constraint
    {
        public const double Scale = 0.1;
        /// <summary>How well the current position must satisfy a mate for its geometry to be believed: 0.1 mm, 0.06 degrees.</summary>
        const double Near = 1e-4, Straight = 1e-3;

        public RawMate Mate;
        public Entity A, B;
        public List<double[]> Rows = new List<double[]>();
        /// <summary>Why the rows cannot be trusted to be complete. Null when they are.</summary>
        public string Unsure;
        /// <summary>False when the parts do not sit as the mate says.</summary>
        public bool Holds = true;
        /// <summary>The direction a limited distance is measured along, from B to A.</summary>
        public V Along;

        readonly V about;

        public Constraint(RawMate mate, Entity a, Entity b, V about)
        {
            Mate = mate; A = a; B = b; this.about = about;
            switch (mate.Type)
            {
                case SwMate.Coincident: case SwMate.Distance: Distance(mate.Type == SwMate.Distance); break;
                case SwMate.Concentric: Concentric(); if (mate.LockRotation && a.IsAxis) Turn(a.Direction); break;
                case SwMate.Screw: Concentric(); break;
                case SwMate.Parallel: Parallel(); break;
                case SwMate.Perpendicular: Perpendicular(); break;
                case SwMate.Angle: Angle(); break;
                case SwMate.Tangent: Tangent(); break;
                case SwMate.Hinge: Concentric(); if (a.IsAxis) Slide(a.Point, a.Direction); break;
                case SwMate.Slot:
                    if (mate.Option is int slot && slot != 0) Concentric();
                    else Give("is a slot mate that leaves the bolt free along the slot");
                    break;
                case SwMate.Lock: case SwMate.InPlace: case SwMate.Coordinate: case SwMate.ProfileCenter: case SwMate.Magnetic: Fix(); break;
                default: Give("is of a kind this program does not read (" + mate.Type + ")"); break;
            }
        }
        /// <summary>A width mate: the tab's middle stays on the groove's middle plane.</summary>
        public static Constraint Width(RawMate mate, Entity groove, V middle, Entity tab, V tabMiddle, bool free, V about)
        {
            var c = new Constraint(mate, tab, groove, about, 0);
            if (tab.IsPlane) c.Align(tab.Direction, groove.Direction); else c.Row(tab.Direction.Cross(groove.Direction), new V(0, 0, 0));
            if (!free) { c.Slide(tabMiddle, groove.Direction); c.Check(Math.Abs((tabMiddle - middle).Dot(groove.Direction)) < Near); }
            return c;
        }
        Constraint(RawMate mate, Entity a, Entity b, V about, int _) { Mate = mate; A = a; B = b; this.about = about; }
        public static Constraint Unread(RawMate mate, Entity a, Entity b, string why) => new Constraint(mate, a, b, a.Point, 0) { Unsure = why };

        void Give(string why) => Unsure = Unsure ?? why;
        void Check(bool ok) => Holds &= ok;
        void Row(V turn, V move)
        {
            var row = new[] { turn.X, turn.Y, turn.Z, move.X, move.Y, move.Z };
            if (row.Sum(x => x * x) > 1e-12) Rows.Add(row);
        }
        /// <summary>No turning about d.</summary>
        void Turn(V d) => Row(d, new V(0, 0, 0));
        /// <summary>The body point p does not move along n: n . (v + w x q) = 0.</summary>
        void Slide(V p, V n) => Row(((p - about) * (1 / Scale)).Cross(n), n);
        /// <summary>a stays along b: no turning about anything square to it.</summary>
        void Align(V a, V b)
        {
            Check(a.Cross(b).Length < Straight);
            var (s, t) = V.Across(b);
            Turn(s); Turn(t);
        }
        void Fix() { foreach (var d in new[] { Frame.Identity.X, Frame.Identity.Y, Frame.Identity.Z }) { Turn(d); Slide(about, d); } }

        void Concentric()
        {
            if (A.IsAxis && B.IsAxis)
            {
                Align(A.Direction, B.Direction);
                Check((A.Point - B.Point).Reject(B.Direction).Length < Near);
                var (s, t) = V.Across(B.Direction);
                Slide(A.Point, s); Slide(A.Point, t);
            }
            else if (A.IsPoint && B.IsPoint) Meet(A.Point, B.Point);
            else if (A.IsPoint && B.IsAxis) OnLine(A.Point, B);
            else if (A.IsAxis && B.IsPoint) OnLine(B.Point, A);
            else Give("joins shapes this program does not read");
        }
        void Meet(V a, V b)
        {
            Check((a - b).Length < Near);
            foreach (var d in new[] { Frame.Identity.X, Frame.Identity.Y, Frame.Identity.Z }) Slide(a, d);
        }
        void OnLine(V p, Entity line)
        {
            Check((p - line.Point).Reject(line.Direction).Length < Near);
            var (s, t) = V.Across(line.Direction);
            Slide(p, s); Slide(p, t);
        }

        /// <summary>Coincident is a distance of nothing. A limited distance forbids only the turning.</summary>
        void Distance(bool apart)
        {
            Entity a = A, b = B;
            // A circular edge lying in a plane has the plane's own directions.
            if (a.Type == SwEntity.Circle && b.IsPlane) a = a.As(SwEntity.Plane);
            if (b.Type == SwEntity.Circle && a.IsPlane) b = b.As(SwEntity.Plane);
            var gap = a.Point - b.Point;
            if (!apart && (a.Type == SwEntity.Circle || b.Type == SwEntity.Circle) && a.IsAxis && b.IsAxis)
                Give("joins two circular edges, which may or may not hold them in the same plane");
            else if (a.IsPlane && b.IsPlane) { Align(a.Direction, b.Direction); Hold(a.Point, b.Direction, gap, apart); }
            else if (a.IsPlane && b.IsAxis || a.IsAxis && b.IsPlane)
            {
                V n = a.IsPlane ? a.Direction : b.Direction, d = a.IsPlane ? b.Direction : a.Direction;
                Check(Math.Abs(n.Dot(d)) < Straight);
                Turn(d.Cross(n)); Hold(a.IsPlane ? b.Point : a.Point, n, gap, apart);
            }
            else if (a.IsAxis && b.IsAxis)
            {
                gap = gap.Reject(b.Direction);
                if (gap.Length < 1e-7) { if (apart && Mate.Limited) { Align(a.Direction, b.Direction); return; } Concentric(); return; }
                Align(a.Direction, b.Direction);
                if (!apart) { Check(gap.Length < Near); Concentric(); return; }
                Hold(a.Point, gap.Unit(), gap, true);
            }
            else if (a.IsPlane && b.IsPoint) Hold(b.Point, a.Direction, gap, apart);
            else if (a.IsPoint && b.IsPlane) Hold(a.Point, b.Direction, gap, apart);
            else if (!apart || gap.Length < 1e-7 && !Mate.Limited) Concentric();
            else if (a.IsPoint && b.IsPoint) Hold(a.Point, gap.Unit(), gap, true);
            else
            {
                var axis = a.IsAxis ? a : b;
                gap = gap.Reject(axis.Direction);
                if (gap.Length > 1e-7) Hold(a.IsPoint ? a.Point : b.Point, gap.Unit(), gap, true);
            }
        }
        void Hold(V p, V n, V gap, bool apart)
        {
            Along = n;
            if (!apart) Check(Math.Abs(gap.Dot(n)) < Near);
            else if (!Mate.Limited && Mate.Value is double d && A.Type != SwEntity.Cylinder && B.Type != SwEntity.Cylinder)
                Check(Math.Abs(Math.Abs(gap.Dot(n)) - Math.Abs(d)) < Near);
            if (!Mate.Limited) Slide(p, n);
        }
        void Parallel()
        {
            if (A.IsPoint || B.IsPoint) Give("joins shapes this program does not read");
            else if (A.IsPlane == B.IsPlane) Align(A.Direction, B.Direction);
            else { Check(Math.Abs(A.Direction.Dot(B.Direction)) < Straight); Turn(A.Direction.Cross(B.Direction)); }
        }
        void Perpendicular()
        {
            if (A.IsPoint || B.IsPoint) Give("joins shapes this program does not read");
            else if (A.IsPlane != B.IsPlane) Align(A.Direction, B.Direction);
            else { Check(Math.Abs(A.Direction.Dot(B.Direction)) < Straight); Turn(A.Direction.Cross(B.Direction)); }
        }
        void Angle()
        {
            if (A.IsPoint || B.IsPoint) { Give("joins shapes this program does not read"); return; }
            if (Mate.Limited) return;
            var turn = A.Direction.Cross(B.Direction);
            // At 0 or 180 degrees the angle cannot change either way to first order: it is parallel.
            if (turn.Length < Straight) Align(A.Direction, B.Direction); else Turn(turn.Unit());
        }
        void Tangent()
        {
            Entity plane = A.IsPlane ? A : B.IsPlane ? B : null, round = A.IsPlane ? B : A;
            if (plane != null && round.Type == SwEntity.Cylinder)
            {
                Check(Math.Abs(plane.Direction.Dot(round.Direction)) < Straight);
                Turn(round.Direction.Cross(plane.Direction)); Slide(round.Point, plane.Direction);
            }
            else if (plane != null && round.Type == SwEntity.Sphere) Slide(round.Point, plane.Direction);
            else Give("is tangent to a curved face");
        }
    }

    /// <summary>The motion that a set of constraints leaves free.</summary>
    public sealed class Freedom
    {
        public int Degrees;
        /// <summary>The joint that motion is, or null when the format has no joint for it.</summary>
        public MateKind? Kind;
        public V Origin, Axis;

        public static Freedom Of(IEnumerable<Constraint> constraints, V about)
        {
            var jj = new double[6, 6];
            foreach (var r in constraints.SelectMany(c => c.Rows))
                for (int i = 0; i < 6; i++) for (int k = 0; k < 6; k++) jj[i, k] += r[i] * r[k];
            // Eigenvalues are squared singular values. 2e-3 of a unit row is a little more than the
            // misfit `Holds` accepts (0.1 mm on the 100 mm scale, 1e-3 rad), so a tolerated misfit is
            // never mistaken for one more constraint. No real lever arm is under 0.2 mm.
            var (values, vectors) = Symmetric.Eigen(jj);
            var free = vectors.Where((_, i) => values[i] < 4e-6).ToArray();
            var f = new Freedom { Degrees = free.Length, Origin = about, Axis = new V(0, 0, 1) };
            if (free.Length == 0) { f.Kind = MateKind.Fastened; return f; }
            if (free.Length > 4) return f;

            // Split the free motions into pure slides and turns. The basis is orthonormal, so the
            // turns' own movement comes out square to every slide.
            int n = free.Length;
            V W(double[] x) => new V(x[0], x[1], x[2]);
            V U(double[] x) => new V(x[3], x[4], x[5]);
            var ww = new double[n, n];
            for (int i = 0; i < n; i++) for (int k = 0; k < n; k++) ww[i, k] = W(free[i]).Dot(W(free[k]));
            var (turning, mix) = Symmetric.Eigen(ww);
            var slides = new List<V>();
            var turns = new List<(V w, V v)>();
            for (int i = 0; i < n; i++)
            {
                var x = new double[6];
                for (int k = 0; k < n; k++) for (int d = 0; d < 6; d++) x[d] += mix[i][k] * free[k][d];
                if (turning[i] < 1e-5) slides.Add(U(x).Unit());
                else { var l = W(x).Length; turns.Add((W(x) * (1 / l), U(x) * (Constraint.Scale / l))); }
            }
            const double small = 2e-3; // sine of an angle
            if (turns.Count == 0) { if (n == 1) f.Set(MateKind.Slider, slides[0], about); return f; }
            if (turns.Count == 3)
            {
                if (n == 3 && Centre(turns) is V c) f.Set(MateKind.Ball, new V(0, 0, 1), about + c);
                return f;
            }
            if (turns.Count != 1) return f;
            var (w, v) = turns[0];
            bool pure = Math.Abs(v.Dot(w)) < small * Constraint.Scale; // no screw motion
            var on = about + w.Cross(v); // the point nearest `about` that the turn leaves still
            if (n == 1 && pure) f.Set(MateKind.Revolute, w, on);
            else if (n == 2 && pure && slides[0].Cross(w).Length < small) f.Set(MateKind.Cylindrical, w, on);
            else if (n == 2 && pure && Math.Abs(slides[0].Dot(w)) < small) f.Set(MateKind.PinSlot, w, on);
            else if (n == 3 && pure && slides.All(s => Math.Abs(s.Dot(w)) < small)) f.Set(MateKind.Planar, w, about);
            else if (n == 4) f.Set(MateKind.Parallel, w, about);
            return f;
        }

        /// <summary>The point three turns share, relative to `about`: v = c x w for each.</summary>
        static V? Centre(List<(V w, V v)> t)
        {
            // The turns are independent; the least-squares c of w x c = -v is exact when they share a point.
            var m = new double[3, 3];
            var r = new V(0, 0, 0);
            foreach (var (w, v) in t)
            {
                double[] a = w.Array();
                for (int i = 0; i < 3; i++) for (int k = 0; k < 3; k++) m[i, k] += (i == k ? w.Dot(w) : 0) - a[i] * a[k];
                r += w.Cross(v);
            }
            var (l, e) = Symmetric.Eigen(m);
            var c = new V(0, 0, 0);
            for (int i = 0; i < 3; i++) { var d = new V(e[i][0], e[i][1], e[i][2]); c += d * (d.Dot(r) / l[i]); }
            return t.All(x => (c.Cross(x.w) - x.v).Length < 2e-4) ? c : (V?)null;
        }

        void Set(MateKind kind, V axis, V origin)
        {
            // Eigenvectors have no sign of their own: point the axis along its largest component.
            double[] a = axis.Array();
            int big = Math.Abs(a[0]) > Math.Abs(a[1]) - 1e-9 ? 0 : 1;
            if (Math.Abs(a[2]) > Math.Abs(a[big]) + 1e-9) big = 2;
            axis = (axis * (a[big] < 0 ? -1 : 1)).Unit();
            double Clean(double x) => Math.Abs(x) < 1e-9 ? 0 : x;
            Kind = kind;
            Axis = new V(Clean(axis.X), Clean(axis.Y), Clean(axis.Z)).Unit();
            Origin = origin;
        }
    }
}
