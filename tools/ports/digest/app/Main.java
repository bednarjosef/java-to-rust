package app;

import com.tdunning.math.stats.AVLTreeDigest;
import com.tdunning.math.stats.Centroid;
import com.tdunning.math.stats.MergingDigest;
import com.tdunning.math.stats.TDigest;

/** How long requests took, told by quantiles. */
public class Main {
    static double next(long[] seed) {
        seed[0] = seed[0] * 6364136223846793005L + 1442695040888963407L;
        return (seed[0] >>> 11) / (double) (1L << 53);
    }

    static void report(String name, TDigest digest) {
        System.out.printf("%s n=%d min=%.3f max=%.3f%n", name, digest.size(), digest.getMin(), digest.getMax());
        for (double q : new double[] {0, 0.01, 0.25, 0.5, 0.9, 0.99, 1}) {
            System.out.printf("  %.2f %.4f %.4f%n", q, digest.quantile(q), digest.cdf(digest.quantile(q)));
        }
        double weight = 0;
        for (Centroid c : digest.centroids()) {
            weight += c.count();
        }
        System.out.printf("  %d parts, %.0f%n", digest.centroids().size() > 10 ? 1 : 0, weight);
    }

    public static void main(String[] args) {
        long[] seed = {42};
        TDigest merging = new MergingDigest(100);
        TDigest second = TDigest.createMergingDigest(50);
        for (int i = 0; i < 20000; i++) {
            double x = -Math.log(1 - next(seed));
            merging.add(x);
            if (i % 3 == 0) {
                second.add(x * 2);
            }
        }
        report("merging", merging);
        report("second", second);
        merging.add(second);
        report("both", merging);
        System.out.println(new MergingDigest(100).quantile(0.5));
    }
}
