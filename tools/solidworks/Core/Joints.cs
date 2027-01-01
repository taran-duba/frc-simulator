using System;
using System.Collections.Generic;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    /// <summary>
    /// Turns mates into joints. SolidWorks mates are constraints: a hinge is a concentric mate plus a
    /// coincident one, often to two different parts of the same bracket. So parts that are held
    /// solidly are first joined into one body, again and again, and only then is the motion left
    /// between each pair of bodies read as a joint. Subassemblies are solved from the inside out.
    /// When the motion cannot be described the pair is exported as fastened, and a note says so.
    /// </summary>
    public sealed class Joints
    {
        sealed class Link
        {
            public RawMate Mate;
            public string A, B;
            public Entity EA, EB;
            /// <summary>The faces a limited angle is measured between, where they are not EA and EB.</summary>
            public Entity AngleA, AngleB;
            /// <summary>Says how two parts move together, not how one is held by the other.</summary>
            public bool Weak;
            public Func<V, Constraint> Build;
            public Link Flip() => new Link { Mate = Mate, A = B, B = A, EA = EB, EB = EA, AngleA = AngleB, AngleB = AngleA, Weak = Weak, Build = Build };
            public V Middle => EA.Known && EB.Known ? (EA.Point + EB.Point) * 0.5 : EA.Point;
        }
        sealed class Joint { public Node Owner; public string A, B; public int Mate; }

        readonly Tree tree;
        readonly Definition def;
        readonly Notes notes;
        readonly Sets solid = new Sets(), linked = new Sets();
        readonly Dictionary<string, Node> stands = new Dictionary<string, Node>(StringComparer.OrdinalIgnoreCase);
        readonly List<Joint> joints = new List<Joint>();

        Joints(Tree tree, Definition def, Notes notes) { this.tree = tree; this.def = def; this.notes = notes; }

        /// <summary>`mates` are placed in the top assembly's frame, by the id of the assembly that owns them.</summary>
        public static void Solve(Tree tree, IDictionary<string, List<RawMate>> mates, Definition def, Notes notes)
        {
            var j = new Joints(tree, def, notes);
            List<RawMate> Of(Node n) => mates.TryGetValue(n.Id, out var m) ? m : new List<RawMate>();
            // The deepest assemblies first: what stands for a subassembly must be known to its parent.
            foreach (var a in tree.Assemblies.Where(a => a.Children.Count > 0).OrderByDescending(a => a.Id.Count(c => c == '/')))
                j.Assembly(a, Of(a));
            j.Assembly(tree.Root, Of(tree.Root));
            foreach (var a in new[] { tree.Root }.Concat(tree.Assemblies))
                foreach (var m in Of(a)) j.Relate(a, m);
        }

        static string Label(Node owner, string name) => owner.Id == "" ? name : owner.Id + ": " + name;

        void Assembly(Node owner, List<RawMate> mates)
        {
            var links = mates.SelectMany(m => Links(owner, m)).ToList();
            int emitted = def.Mates.Count;
            // Remembered when this assembly is done, for the assemblies that hold it.
            try { Solve(owner, links, mates, emitted); }
            finally { if (owner.Id != "" && def.Mates.Skip(emitted).Any(k => k.Kind != MateKind.Fastened)) moving.Add(owner.Id); }
        }
        /// <summary>Ids of the subassemblies that have a joint that moves, their own or one further down.</summary>
        readonly HashSet<string> moving = new HashSet<string>();

        void Solve(Node owner, List<Link> links, List<RawMate> mates, int emitted)
        {
            var held = new List<Link>();
            foreach (var c in owner.Children.Where(c => c.Fixed && !c.Envelope))
            {
                solid.Join(owner.Id, c.Id);
                held.Add(new Link { Mate = new RawMate { Name = "Fixed", Type = SwMate.Lock }, A = c.Id, B = owner.Id, EA = At(c), EB = At(owner) });
            }

            // Join what is held solidly until nothing more joins.
            for (bool more = true; more;)
            {
                more = false;
                foreach (var pair in Pairs(links))
                {
                    var c = Build(pair);
                    if (Freedom.Of(c.Where(x => x.Unsure == null), About(pair)).Degrees != 0 || !solid.Join(pair[0].A, pair[0].B)) continue;
                    held.Add(Named(pair)); more = true;
                }
            }
            if (owner.Id != "") Stand(owner);

            foreach (var h in held)
            {
                linked.Join(h.B, h.A);
                // A fixed part at the top carries `fixed`; it needs no mate to say so again.
                if (owner.Id == "" && h.Mate.Name == "Fixed" && Leaf(h.EA, owner)?.Index is int top && def.Components[top].Fixed) continue;
                Emit(owner, h, new Freedom { Kind = MateKind.Fastened, Origin = h.Middle, Axis = new V(0, 0, 1) }, null);
            }

            // Now the joints that are certain, then the pairs that are not.
            var doubtful = new List<(List<Link> pair, string why)>();
            foreach (var pair in Pairs(links))
            {
                var about = About(pair);
                var all = Build(pair);
                var free = Freedom.Of(all.Where(x => x.Unsure == null), about);
                var bad = all.FirstOrDefault(x => x.Unsure != null && !pair.First(l => l.Mate == x.Mate).Weak);
                if (bad != null) doubtful.Add((pair, "one of their mates " + bad.Unsure));
                else if (free.Kind == null) doubtful.Add((pair, "their mates leave " + free.Degrees + " free motions that no single joint describes"));
                else
                {
                    linked.Join(pair[0].B, pair[0].A);
                    var limits = Limits(owner, pair, all, free);
                    if (Emit(owner, Named(pair), free, limits) is int i)
                        joints.Add(new Joint { Owner = owner, A = pair[0].A, B = pair[0].B, Mate = i });
                }
            }
            foreach (var (pair, why) in doubtful)
            {
                var link = Named(pair);
                var names = Label(owner, link.Mate.Name) + " (" + link.A + " and " + (link.B == "" ? "the assembly" : link.B) + "): " + why;
                if (linked.Join(link.B, link.A))
                {
                    Emit(owner, link, new Freedom { Kind = MateKind.Fastened, Origin = link.Middle, Axis = new V(0, 0, 1) }, null);
                    notes.Add("Exported as fastened because the motion was not clear. Set the joint in Fieldlab if it should move:", names);
                }
                else notes.Add("Left out, because other mates already connect these parts:", names);
            }

            var loose = tree.Bodies(owner).Where(b => !b.Envelope && !linked.Same(b.Id, owner.Id) && Leaf(At(b), owner) != null).ToList();
            if (owner.Id != "" && !owner.Flexible)
            {
                // SolidWorks moves a rigid subassembly as one piece, so a part nobody mated still goes with it.
                // When that subassembly has joints that move, a part without mates may belong on the
                // moving side: the copies of a component pattern or a mirror have no mates of their own.
                // A joint inside a subassembly of this one counts too: those were solved before it.
                bool moves = def.Mates.Skip(emitted).Any(k => k.Kind != MateKind.Fastened) || moving.Any(id => id.StartsWith(owner.Id + "/", StringComparison.Ordinal));
                foreach (var b in loose)
                {
                    if (!linked.Join(owner.Id, b.Id)) continue;
                    if (moves) notes.Add("Not mated inside a subassembly that has moving joints, so fastened to its fixed part. Patterned and mirrored copies come out like this. Put them in the moving group in Fieldlab if they move:", b.Id);
                    solid.Join(owner.Id, b.Id);
                    Emit(owner, new Link { Mate = new RawMate { Name = "Not mated" }, A = b.Id, B = owner.Id, EA = At(b), EB = At(owner) },
                        new Freedom { Kind = MateKind.Fastened, Origin = b.Placement.T, Axis = new V(0, 0, 1) }, null);
                }
            }
            else if (owner.Id == "")
                foreach (var b in loose)
                    notes.Add("Not connected to anything fixed by a mate. Fieldlab adds these to the chassis unless you group them:", b.Id);
        }

        /// <summary>
        /// Picks the part that stands for a subassembly where a mate names the subassembly itself:
        /// one that is solid with its frame, else the first part of its largest solid piece.
        /// </summary>
        void Stand(Node owner)
        {
            var bodies = tree.Bodies(owner).Where(b => Leaf(At(b), owner) != null).ToList();
            if (bodies.Count == 0) return;
            var pick = bodies.FirstOrDefault(b => solid.Same(b.Id, owner.Id));
            if (pick == null)
            {
                pick = bodies.GroupBy(b => solid.Of(b.Id)).OrderByDescending(g => g.Count()).First().First();
                solid.Join(owner.Id, pick.Id);
            }
            linked.Join(owner.Id, pick.Id);
            stands[owner.Id] = Leaf(At(pick), owner);
        }

        static Entity At(Node n) => new Entity { Component = n.Id == "" ? null : n.Id, Type = SwEntity.Point, Point = n.Placement.T };

        /// <summary>The part a mate's side is written against. Null for the top assembly's own frame.</summary>
        Node Leaf(Entity e, Node owner)
        {
            var n = e.Component == null ? owner : tree.Find(e.Component);
            if (n == null || n.Id == "") return null;
            return n.Index != null ? n : stands.TryGetValue(n.Id, out var s) ? s : null;
        }

        int? Emit(Node owner, Link l, Freedom f, double[] limits)
        {
            Node a = Leaf(l.EA, owner), b = Leaf(l.EB, owner);
            if (a == null || a == b) return null;
            // A side that is neither the top assembly nor a part has no geometry left to hold on to.
            if (b == null && !(owner.Id == "" && l.EB.Component == null)) return null;
            def.Mates.Add(new Mate { Name = Label(owner, l.Mate.Name), Kind = f.Kind.Value, A = a.Index.Value, B = b?.Index, Origin = f.Origin, Axis = f.Axis, Limits = limits });
            return def.Mates.Count - 1;
        }

        /// <summary>Links between bodies that are not yet one, gathered by pair, in tree order.</summary>
        List<List<Link>> Pairs(List<Link> links)
        {
            var found = new Dictionary<string, List<Link>>(StringComparer.OrdinalIgnoreCase);
            var order = new List<List<Link>>();
            foreach (var l in links)
            {
                string a = solid.Of(l.A), b = solid.Of(l.B);
                if (string.Equals(a, b, StringComparison.OrdinalIgnoreCase)) continue;
                if (found.TryGetValue(a + "|" + b, out var pair)) pair.Add(l);
                else if (found.TryGetValue(b + "|" + a, out pair)) pair.Add(l.Flip());
                else { found[a + "|" + b] = pair = new List<Link> { l }; order.Add(pair); }
            }
            // The assembly itself is always side B: the format writes it as an absent `b`.
            return order.Select(p => solid.Same(p[0].A, "") ? p.Select(l => l.Flip()).ToList() : p).ToList();
        }
        static V About(List<Link> pair) => pair.Aggregate(new V(0, 0, 0), (s, l) => s + l.Middle) * (1.0 / pair.Count);
        List<Constraint> Build(List<Link> pair)
        {
            var about = About(pair);
            return pair.Select(l =>
            {
                var c = l.Build(about);
                if (c.Unsure == null && !c.Holds) c.Unsure = "is not satisfied where the parts are now";
                return c;
            }).ToList();
        }
        static Link Named(List<Link> pair)
        {
            var names = pair.Select(l => l.Mate.Name).Distinct().ToList();
            var name = string.Join(" + ", names.Take(3)) + (names.Count > 3 ? " + " + (names.Count - 3) + " more" : "");
            var l0 = pair[0];
            return new Link { Mate = new RawMate { Name = name, Type = l0.Mate.Type }, A = l0.A, B = l0.B, EA = l0.EA, EB = l0.EB };
        }

        // ---- One mate to links between bodies ----
        IEnumerable<Link> Links(Node owner, RawMate m)
        {
            if (m.Type == SwMate.Gear || m.Type == SwMate.RackPinion || m.Type == SwMate.LinearCoupler) yield break;
            var sides = new List<(string body, List<Entity> on)>();
            foreach (var e in m.Entities)
            {
                var body = e.Component == null ? owner : tree.Body(e.Component, owner);
                if (body == null || body.Envelope) yield break; // suppressed, or only there for reference
                int i = sides.FindIndex(s => s.body == body.Id);
                if (i < 0) sides.Add((body.Id, new List<Entity> { e })); else sides[i].on.Add(e);
            }
            if (sides.Count < 2) yield break; // within one body: it cannot move either way
            if (m.Type == SwMate.Symmetric || m.Type == SwMate.Width && sides.Count > 2)
            {
                notes.Add("Mirror and centre mates across three parts are not carried over. Each part keeps the motion its other mates leave:", Label(owner, m.Name));
                for (int i = 1; i < sides.Count; i++)
                    yield return Weak(m, sides[i], sides[0], "ties three parts together");
                yield break;
            }
            Entity a = sides[0].on[0], b = sides[1].on[0];
            if (m.Type == SwMate.Width) { yield return Width(m, sides[0], sides[1]); yield break; }
            if (m.Type == SwMate.Hinge)
            {
                a = sides[0].on.FirstOrDefault(e => e.IsAxis && e.Known) ?? a;
                b = sides[1].on.FirstOrDefault(e => e.IsAxis && e.Known) ?? b;
            }
            bool whole = m.Type == SwMate.Lock || m.Type == SwMate.InPlace || m.Type == SwMate.Coordinate || m.Type == SwMate.ProfileCenter || m.Type == SwMate.Magnetic;
            if (whole && !(a.Known && b.Known)) { a = At(tree.Find(sides[0].body)); b = At(tree.Find(sides[1].body)); }
            if (m.Type == SwMate.ProfileCenter && !m.LockRotation)
                notes.Add("Profile centre mates that leave the turning free are exported as fastened:", Label(owner, m.Name));
            var link = new Link { Mate = m, A = sides[0].body, B = sides[1].body, EA = a, EB = b };
            // A hinge names two axes, two faces that touch, then the two faces its angle is between.
            if (m.Type == SwMate.Hinge && sides[0].on.Count == 3 && sides[1].on.Count == 3) { link.AngleA = sides[0].on[2]; link.AngleB = sides[1].on[2]; }
            if (!a.Known || !b.Known) link.Build = _ => Constraint.Unread(m, a, b, "joins shapes this program does not read");
            else link.Build = about => new Constraint(m, a, b, about);
            yield return link;
        }
        static Link Weak(RawMate m, (string body, List<Entity> on) a, (string body, List<Entity> on) b, string why) => new Link
        {
            Mate = m, A = a.body, B = b.body, EA = a.on[0], EB = b.on[0], Weak = true,
            Build = _ => Constraint.Unread(m, a.on[0], b.on[0], why)
        };
        static Link Width(RawMate m, (string body, List<Entity> on) x, (string body, List<Entity> on) y)
        {
            bool Flat(List<Entity> on) => on.Count == 2 && on.All(e => e.IsPlane && e.Known) && on[0].Direction.Cross(on[1].Direction).Length < 1e-3;
            V Middle(List<Entity> on) => on.Aggregate(new V(0, 0, 0), (s, e) => s + e.Point) * (1.0 / on.Count);
            var link = new Link { Mate = m, A = x.body, B = y.body, EA = x.on[0], EB = y.on[0] };
            var (groove, tab) = Flat(y.on) ? (y.on, x.on) : (x.on, y.on);
            bool round = tab.Count == 1 && tab[0].IsAxis && tab[0].Known;
            // swMateWidthOptions_e: 0 centred, 1 free between the faces. The others hold a set distance.
            if (Flat(groove) && (Flat(tab) || round))
                link.Build = about =>
                {
                    var c = Constraint.Width(m, groove[0], Middle(groove), tab[0], Middle(tab), m.Option == 1, about);
                    if (m.Option == 2 || m.Option == 3) c.Holds = true; // held off centre on purpose
                    return c;
                };
            else link.Build = _ => Constraint.Unread(m, link.EA, link.EB, "is a width mate on faces that are not parallel");
            return link;
        }

        // ---- Travel limits ----
        double[] Limits(Node owner, List<Link> pair, List<Constraint> built, Freedom f)
        {
            double[] span = null;
            foreach (var (m, l) in built.Select((c, i) => (c, pair[i])).Where(x => x.Item1.Mate.Limited && x.Item1.Unsure == null))
            {
                var name = Label(owner, m.Mate.Name);
                double[] got = null;
                bool angle = m.Mate.Type == SwMate.Angle || m.Mate.Type == SwMate.Hinge;
                if (m.Mate.Min == null || m.Mate.Max == null) { }
                else if (f.Kind == MateKind.Revolute && angle) got = Turning(m.Mate, l, f.Axis, name);
                else if (f.Kind == MateKind.Slider && !angle) got = Sliding(m, l, f.Axis);
                if (got == null) { notes.Add("Has travel limits that could not be carried over. Set them in Fieldlab:", name); continue; }
                span = span == null ? got : new[] { Math.Max(span[0], got[0]), Math.Min(span[1], got[1]) };
            }
            return span != null && span[0] <= span[1] ? span : null;
        }
        static double[] Range(double now, double rate, RawMate m)
        {
            double p = (m.Min.Value - now) / rate, q = (m.Max.Value - now) / rate;
            return new[] { Math.Min(p, q), Math.Max(p, q) };
        }
        static double[] Sliding(Constraint c, Link l, V axis)
        {
            // Along points from B toward A or away from it; a distance itself has no sign. When the
            // parts touch there is no telling which way opens the gap.
            double gap = (l.EA.Point - l.EB.Point).Dot(c.Along), rate = Math.Sign(gap) * axis.Dot(c.Along);
            return Math.Abs(gap) < 1e-6 || Math.Abs(rate) < 0.1 ? null : Range(Math.Abs(gap), rate, c.Mate);
        }
        double[] Turning(RawMate m, Link l, V axis, string name)
        {
            Entity ea = l.AngleA ?? l.EA, eb = l.AngleB ?? l.EB;
            if (ea.IsPlane != eb.IsPlane) return null;
            V a = ea.Direction, b = eb.Direction;
            double cos = Math.Max(-1, Math.Min(1, a.Dot(b))), angle = Math.Acos(cos), sin = Math.Sin(angle);
            if (sin < 1e-3) return null; // at 0 or 180 degrees neither way of turning is the first
            double rate = -axis.Cross(a).Dot(b) / sin;
            if (Math.Abs(rate) < 0.99) return null; // the faces are not square to the axis
            // SolidWorks shows the angle between the faces or its complement, on either side of the
            // half turn. Take the reading that matches the dimension.
            var read = new[] { (angle, rate), (Math.PI - angle, -rate), (2 * Math.PI - angle, -rate), (Math.PI + angle, rate) };
            var fit = m.Value is double v ? read.Where(r => Math.Abs(r.Item1 - v) < 2e-3).ToArray() : read.Take(2).ToArray();
            if (fit.Length == 0) return null;
            if (fit.Any(r => r.Item2 * fit[0].Item2 < 0))
            {
                notes.Add("The direction of these angle limits is a guess from the mate's alignment. Check it in Fieldlab:", name);
                fit = new[] { m.AntiAligned ? fit.Last() : fit.First() };
            }
            return Range(fit[0].Item1, fit[0].Item2, m);
        }

        // ---- Gears, racks, screws, couplers ----
        void Relate(Node owner, RawMate m)
        {
            RelationKind kind;
            double? ratio = null;
            Joint ja = null, jb = null;
            var e = m.Entities;
            if (e.Count < 2) return;
            if (m.Type == SwMate.Gear)
            {
                kind = m.Reverse ? RelationKind.Belt : RelationKind.Gear;
                ja = Turner(e[0]); jb = Turner(e[1]);
                if (ja != null && jb != null && m.Numerator is double n && m.Denominator is double d && n > 0 && d > 0)
                {
                    // The two numbers are sizes (teeth or diameters) of the first and second gear, so
                    // the second turns n/d as fast. The picked circles say so too, when they differ:
                    // if they fit the other way round, believe them.
                    double r = n / d, picked = e[0].Radius > 0 && e[1].Radius > 0 ? e[0].Radius / e[1].Radius : 0;
                    if (picked > 0 && Math.Abs(picked * r - 1) < 0.02 && Math.Abs(picked / r - 1) > 0.02) r = 1 / r;
                    double along = def.Mates[ja.Mate].Axis.Dot(def.Mates[jb.Mate].Axis);
                    if (Math.Abs(along) < 0.99) notes.Add("Gears on axes that are not parallel: the ratio is right, the direction may not be:", Label(owner, m.Name));
                    ratio = (m.Reverse ? 1 : -1) * r * Side(ja, e[0]) * Side(jb, e[1]) * (along < 0 ? -1 : 1);
                }
            }
            else if (m.Type == SwMate.RackPinion)
            {
                kind = RelationKind.RackPinion;
                int round = e.FindLastIndex(x => x.Type == SwEntity.Circle || x.Type == SwEntity.Cylinder);
                var rack = e.FirstOrDefault(x => x.Type == SwEntity.Line && x.Component != (round < 0 ? null : e[round].Component));
                if (round >= 0 && rack != null && m.Numerator is double size && size > 0)
                {
                    ja = Turner(e[round]); jb = Slider(rack);
                    if (ja != null && jb != null)
                    {
                        V turn = def.Mates[ja.Mate].Axis, slide = def.Mates[jb.Mate].Axis;
                        // swRackPinionMateDistanceOptions_e: 0 pitch diameter, 1 rack travel per turn.
                        double radius = m.Option == 1 ? size / (2 * Math.PI) : size / 2;
                        // Meshed teeth move together: the rack goes the way the pinion's edge goes.
                        var arm = (rack.Point - e[round].Point).Reject(turn).Reject(rack.Direction);
                        double way = turn.Cross(arm).Dot(slide);
                        if (Math.Abs(way) > 1e-9) ratio = Math.Sign(way) * radius * Side(ja, e[round]) * Side(jb, rack);
                    }
                }
            }
            else if (m.Type == SwMate.LinearCoupler)
            {
                kind = RelationKind.Linear;
                ja = Slider(e[0]); jb = Slider(e[1]);
                if (ja != null && jb != null && m.Numerator is double n && m.Denominator is double d && n > 0 && d > 0)
                    ratio = (m.Reverse ? -1 : 1) * d / n * Side(ja, e[0]) * Side(jb, e[1])
                        * Math.Sign(e[0].Direction.Dot(def.Mates[ja.Mate].Axis)) * Math.Sign(e[1].Direction.Dot(def.Mates[jb.Mate].Axis));
            }
            else if (m.Type == SwMate.Screw)
            {
                kind = RelationKind.Screw;
                // One cylindrical joint carries both motions, so the relation names it twice.
                ja = jb = joints.FirstOrDefault(j => def.Mates[j.Mate].Kind == MateKind.Cylindrical && On(j, e[0]) && Side(j, e[0]) != 0 && Side(j, e[1]) != 0);
                // swScrewMateDistanceOptions_e: 0 turns per metre, 1 metres per turn. A plain thread is right-handed.
                if (ja != null && m.Numerator is double t && t > 0)
                    ratio = (m.Reverse ? -1 : 1) * (m.Option == 1 ? t : 1 / t) / (2 * Math.PI);
            }
            else return;
            if (ratio is double q && q != 0) def.Relations.Add(new Relation { Name = Label(owner, m.Name), Kind = kind, A = ja.Mate, B = jb.Mate, Ratio = q });
            else notes.Add("Gear, rack, screw or coupler mates whose joints or ratio were not found. Set the ratio in Fieldlab:", Label(owner, m.Name));
        }
        /// <summary>1 when the entity is on side A of the joint, -1 on side B, 0 on neither.</summary>
        int Side(Joint j, Entity e)
        {
            if (e.Component == null) return 0;
            var under = j.Owner.Id == "" ? "" : j.Owner.Id + "/";
            if (!e.Component.StartsWith(under, StringComparison.OrdinalIgnoreCase)) return 0;
            var body = tree.Body(e.Component, j.Owner);
            return body == null ? 0 : solid.Same(body.Id, j.A) ? 1 : solid.Same(body.Id, j.B) ? -1 : 0;
        }
        bool On(Joint j, Entity e)
        {
            var m = def.Mates[j.Mate];
            return e.Known && m.Axis.Cross(e.Direction).Length < 1e-3 && (e.Point - m.Origin).Reject(m.Axis).Length < 1e-3;
        }
        /// <summary>The joint this gear turns on: side A first, because a shaft may carry the next joint too.</summary>
        Joint Turner(Entity e) => joints.Where(j => (def.Mates[j.Mate].Kind == MateKind.Revolute || def.Mates[j.Mate].Kind == MateKind.Cylindrical) && On(j, e) && Side(j, e) != 0)
            .OrderByDescending(j => Side(j, e)).FirstOrDefault();
        Joint Slider(Entity e) => joints.Where(j => def.Mates[j.Mate].Kind == MateKind.Slider && e.Known && def.Mates[j.Mate].Axis.Cross(e.Direction).Length < 1e-3 && Side(j, e) != 0)
            .OrderByDescending(j => Side(j, e)).FirstOrDefault();
    }
}
