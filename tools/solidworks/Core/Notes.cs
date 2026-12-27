using System.Collections.Generic;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    /// <summary>What the user should know, grouped so that 200 like cases read as one.</summary>
    public sealed class Notes
    {
        const int Shown = 5;
        readonly List<string> order = new List<string>();
        readonly Dictionary<string, List<string>> items = new Dictionary<string, List<string>>();
        /// <summary>`what` is a full sentence that also reads well followed by a list of names.</summary>
        public void Add(string what, string name = null)
        {
            if (!items.TryGetValue(what, out var list)) { items[what] = list = new List<string>(); order.Add(what); }
            if (name != null && !list.Contains(name)) list.Add(name);
        }
        public IEnumerable<string> Lines()
        {
            foreach (var what in order)
            {
                yield return what;
                foreach (var n in items[what].Take(Shown)) yield return "    " + n;
                if (items[what].Count > Shown) yield return "    and " + (items[what].Count - Shown) + " more";
            }
        }
        public bool Has(string part) => order.Any(o => o.Contains(part));
        public IEnumerable<string> Names(string part) => order.Where(o => o.Contains(part)).SelectMany(o => items[o]);
    }
}
