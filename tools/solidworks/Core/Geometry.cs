using System;

namespace Fieldlab.SolidWorks
{
    /// <summary>A vector or point, metres where it is a length.</summary>
    public readonly struct V
    {
        public readonly double X, Y, Z;
        public V(double x, double y, double z) { X = x; Y = y; Z = z; }
        public static V operator +(V a, V b) => new V(a.X + b.X, a.Y + b.Y, a.Z + b.Z);
        public static V operator -(V a, V b) => new V(a.X - b.X, a.Y - b.Y, a.Z - b.Z);
        public static V operator -(V a) => new V(-a.X, -a.Y, -a.Z);
        public static V operator *(V a, double s) => new V(a.X * s, a.Y * s, a.Z * s);
        public double Dot(V b) => X * b.X + Y * b.Y + Z * b.Z;
        public V Cross(V b) => new V(Y * b.Z - Z * b.Y, Z * b.X - X * b.Z, X * b.Y - Y * b.X);
        public double Length => Math.Sqrt(Dot(this));
        public V Unit() { var l = Length; return l > 0 ? this * (1 / l) : this; }
        /// <summary>The part of this vector square to the unit vector d.</summary>
        public V Reject(V d) => this - d * Dot(d);
        /// <summary>Two unit vectors that complete the unit vector d to a frame.</summary>
        public static (V, V) Across(V d)
        {
            var other = Math.Abs(d.X) < 0.6 ? new V(1, 0, 0) : new V(0, 1, 0);
            var a = other.Reject(d).Unit();
            return (a, d.Cross(a));
        }
        public double[] Array() => new[] { X, Y, Z };
        public override string ToString() => $"({X:0.####}, {Y:0.####}, {Z:0.####})";
    }

    /// <summary>A rigid transform p' = R p + T, R stored as column vectors: where X, Y, Z go.</summary>
    public readonly struct Frame
    {
        public readonly V X, Y, Z, T;
        public Frame(V x, V y, V z, V t) { X = x; Y = y; Z = z; T = t; }
        public static readonly Frame Identity = new Frame(new V(1, 0, 0), new V(0, 1, 0), new V(0, 0, 1), new V(0, 0, 0));

        /// <summary>
        /// From MathTransform.ArrayData: 16 doubles, the rotation in 0..8, translation in metres in
        /// 9..11, scale in 12. SolidWorks multiplies a ROW vector from the left (p' = p R + T), so
        /// the first three numbers are where the component's X axis points: rows of its matrix are
        /// the columns of ours. The ROS SolidWorks to URDF exporter (Utilities/MathOPS.cs,
        /// GetTransformation) reads the array the same way.
        /// </summary>
        public static Frame FromArrayData(double[] d)
        {
            if (d == null || d.Length < 12) throw new FormatException("a component has no position");
            var scale = d.Length > 12 && d[12] > 0 ? d[12] : 1;
            return new Frame(new V(d[0], d[1], d[2]), new V(d[3], d[4], d[5]), new V(d[6], d[7], d[8]), new V(d[9], d[10], d[11])).Scaled(scale);
        }
        Frame Scaled(double s) => Math.Abs(s - 1) < 1e-12 ? this : new Frame(X * s, Y * s, Z * s, T);

        /// <summary>Unit, square axes that turn right-handed: a placement can carry nothing else.</summary>
        public bool Rigid =>
            Math.Abs(X.Length - 1) < 1e-6 && Math.Abs(Y.Length - 1) < 1e-6 &&
            Math.Abs(X.Dot(Y)) < 1e-6 && (X.Cross(Y) - Z).Length < 1e-6;
        public V Turn(V v) => X * v.X + Y * v.Y + Z * v.Z;
        public V Move(V p) => Turn(p) + T;
        public V TurnBack(V v) => new V(X.Dot(v), Y.Dot(v), Z.Dot(v));
        public V MoveBack(V p) => TurnBack(p - T);

        /// <summary>From where `was` puts a thing to where this puts it: this times the inverse of `was`.</summary>
        public Frame After(Frame was)
        {
            // Turn(was⁻¹ e) for each unit axis e.
            V x = Turn(was.TurnBack(Identity.X)), y = Turn(was.TurnBack(Identity.Y)), z = Turn(was.TurnBack(Identity.Z));
            var turned = new Frame(x, y, z, new V(0, 0, 0));
            return new Frame(x, y, z, T - turned.Turn(was.T));
        }

        /// <summary>Quaternion x, y, z, w with w not negative.</summary>
        public double[] Quaternion()
        {
            double xx = X.X, yy = Y.Y, zz = Z.Z, tr = xx + yy + zz, x, y, z, w;
            if (tr > 0) { var s = 2 * Math.Sqrt(tr + 1); w = s / 4; x = (Y.Z - Z.Y) / s; y = (Z.X - X.Z) / s; z = (X.Y - Y.X) / s; }
            else if (xx >= yy && xx >= zz) { var s = 2 * Math.Sqrt(1 + xx - yy - zz); w = (Y.Z - Z.Y) / s; x = s / 4; y = (Y.X + X.Y) / s; z = (Z.X + X.Z) / s; }
            else if (yy >= zz) { var s = 2 * Math.Sqrt(1 + yy - xx - zz); w = (Z.X - X.Z) / s; x = (Y.X + X.Y) / s; y = s / 4; z = (Z.Y + Y.Z) / s; }
            else { var s = 2 * Math.Sqrt(1 + zz - xx - yy); w = (X.Y - Y.X) / s; x = (Z.X + X.Z) / s; y = (Z.Y + Y.Z) / s; z = s / 4; }
            var n = (w < 0 ? -1 : 1) / Math.Sqrt(x * x + y * y + z * z + w * w);
            return new[] { x * n, y * n, z * n, w * n };
        }

        /// <summary>A symmetric tensor xx, yy, zz, xy, xz, yz turned from the part to the assembly.</summary>
        public double[] TurnTensor(double[] t)
        {
            // The matrix's rows: R t Rᵀ is each pair of rows through the tensor.
            var rows = new[] { new V(X.X, Y.X, Z.X), new V(X.Y, Y.Y, Z.Y), new V(X.Z, Y.Z, Z.Z) };
            double At(int i, int j)
            {
                V a = rows[i], b = rows[j];
                var tb = new V(t[0] * b.X + t[3] * b.Y + t[4] * b.Z, t[3] * b.X + t[1] * b.Y + t[5] * b.Z, t[4] * b.X + t[5] * b.Y + t[2] * b.Z);
                return a.Dot(tb);
            }
            return new[] { At(0, 0), At(1, 1), At(2, 2), At(0, 1), At(0, 2), At(1, 2) };
        }
    }

    public static class Symmetric
    {
        /// <summary>Eigenvalues (ascending) and unit eigenvectors, as rows, of a small symmetric matrix (Jacobi).</summary>
        public static (double[] values, double[][] vectors) Eigen(double[,] m)
        {
            int n = m.GetLength(0);
            var a = (double[,])m.Clone();
            var v = new double[n, n];
            for (int i = 0; i < n; i++) v[i, i] = 1;
            for (int sweep = 0; sweep < 60; sweep++)
            {
                double off = 0;
                for (int i = 0; i < n; i++) for (int j = i + 1; j < n; j++) off += a[i, j] * a[i, j];
                if (off < 1e-30) break;
                for (int p = 0; p < n; p++)
                    for (int q = p + 1; q < n; q++)
                    {
                        if (Math.Abs(a[p, q]) < 1e-300) continue;
                        double th = (a[q, q] - a[p, p]) / (2 * a[p, q]);
                        double t = (th >= 0 ? 1 : -1) / (Math.Abs(th) + Math.Sqrt(th * th + 1)), c = 1 / Math.Sqrt(t * t + 1), s = t * c;
                        for (int k = 0; k < n; k++) { double x = a[k, p], y = a[k, q]; a[k, p] = c * x - s * y; a[k, q] = s * x + c * y; }
                        for (int k = 0; k < n; k++) { double x = a[p, k], y = a[q, k]; a[p, k] = c * x - s * y; a[q, k] = s * x + c * y; }
                        for (int k = 0; k < n; k++) { double x = v[k, p], y = v[k, q]; v[k, p] = c * x - s * y; v[k, q] = s * x + c * y; }
                    }
            }
            var order = new int[n];
            for (int i = 0; i < n; i++) order[i] = i;
            var diag = new double[n];
            for (int i = 0; i < n; i++) diag[i] = a[i, i];
            Array.Sort(diag, order);
            var vectors = new double[n][];
            for (int i = 0; i < n; i++) { vectors[i] = new double[n]; for (int k = 0; k < n; k++) vectors[i][k] = v[k, order[i]]; }
            return (diag, vectors);
        }
    }
}
