package app;

import com.tdunning.math.stats.Centroid;
import com.tdunning.math.stats.MergingDigest;
import com.tdunning.math.stats.TDigest;

/** Quantiles of many numbers from a small sketch of them. */
public class Main {
    public static void main(String[] args) {
        MergingDigest all = new MergingDigest(100);
        TDigest low = new MergingDigest(100);
        TDigest high = new MergingDigest(100);
        long seed = 42;
        for (int i = 0; i < 20000; i++) {
            seed = seed * 6364136223846793005L + 1442695040888963407L;
            double x = (seed >>> 11) / (double) (1L << 53);
            double y = -Math.log(1 - x) * 10;
            all.add(y);
            (i % 2 == 0 ? low : high).add(y);
        }
        low.add(high);
        for (double q : new double[] {0, 0.01, 0.25, 0.5, 0.75, 0.99, 0.999, 1}) {
            System.out.printf("%.3f: %.4f %.4f%n", q, all.quantile(q), low.quantile(q));
        }
        System.out.printf("cdf %.4f %.4f%n", all.cdf(10), all.cdf(-1));
        System.out.println(all.size() + " " + low.size() + " " + (all.centroidCount() < 200));
        double weight = 0;
        for (Centroid c : all.centroids()) {
            weight += c.count();
        }
        System.out.printf("%.1f %.4f %.4f%n", weight, all.getMin(), all.getMax());
    }
}
