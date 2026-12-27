using System;
using System.Collections.Generic;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    /// <summary>One component of the open assembly, at any depth.</summary>
    public sealed class Node
    {
        /// <summary>IComponent2.Name2: instance names from the top assembly down, joined by '/'.</summary>
        public string Id;
        public string File, Configuration;
        public bool Assembly, Flexible, Fixed, Hidden, Envelope;
        public Frame Placement;
        /// <summary>Index in Definition.Components; null for a subassembly or a part that is left out.</summary>
        public int? Index;
        /// <summary>The IComponent2 itself, for the calls that need it.</summary>
        public object Handle;
        public List<Node> Children = new List<Node>();
        public string Parent => Id.LastIndexOf('/') is int i && i >= 0 ? Id.Substring(0, i) : "";
        public string Instance => Id.Substring(Id.LastIndexOf('/') + 1);
    }

    public sealed class Tree
    {
        readonly Dictionary<string, Node> nodes = new Dictionary<string, Node>(StringComparer.OrdinalIgnoreCase);
        public readonly Node Root = new Node { Id = "", Assembly = true, Placement = Frame.Identity };
        public readonly List<Node> All = new List<Node>();

        public Tree() => nodes[""] = Root;
        /// <summary>Parents must come before their children, or be missing on purpose (suppressed).</summary>
        public bool Add(Node n)
        {
            if (nodes.ContainsKey(n.Id) || !nodes.TryGetValue(n.Parent, out var parent)) return false;
            nodes[n.Id] = n; parent.Children.Add(n); All.Add(n);
            return true;
        }
        public Node Find(string id) => id != null && nodes.TryGetValue(id, out var n) ? n : null;
        public IEnumerable<Node> Assemblies => All.Where(n => n.Assembly);

        /// <summary>
        /// The body a component belongs to when assembly `owner` solves its own mates: its direct
        /// child, or, inside a flexible subassembly, whichever part or rigid subassembly below moves
        /// on its own. A flexible subassembly named by its own planes is a body too: its frame.
        /// </summary>
        public Node Body(string id, Node owner)
        {
            var under = owner.Id == "" ? "" : owner.Id + "/";
            if (string.Equals(id, owner.Id, StringComparison.OrdinalIgnoreCase)) return owner;
            if (!id.StartsWith(under, StringComparison.OrdinalIgnoreCase)) return null;
            for (int cut = under.Length; ;)
            {
                int next = id.IndexOf('/', cut);
                var n = Find(next < 0 ? id : id.Substring(0, next));
                if (n == null || next < 0 || !(n.Assembly && n.Flexible)) return n;
                cut = next + 1;
            }
        }
        /// <summary>Every body `Body` can return for this owner, in tree order, without flexible frames.</summary>
        public IEnumerable<Node> Bodies(Node owner) =>
            owner.Children.SelectMany(c => c.Assembly && c.Flexible ? Bodies(c) : new[] { c });
    }

    /// <summary>Which bodies are one body. The earliest added name of each set stands for it.</summary>
    public sealed class Sets
    {
        readonly Dictionary<string, string> up = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        public string Of(string a)
        {
            while (up.TryGetValue(a, out var b)) a = b;
            return a;
        }
        public bool Same(string a, string b) => string.Equals(Of(a), Of(b), StringComparison.OrdinalIgnoreCase);
        public bool Join(string a, string b)
        {
            a = Of(a); b = Of(b);
            if (string.Equals(a, b, StringComparison.OrdinalIgnoreCase)) return false;
            up[b] = a;
            return true;
        }
    }
}
