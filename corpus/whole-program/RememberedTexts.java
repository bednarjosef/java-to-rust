import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that work out their text and their hash code once, and keep them. */
public class RememberedTexts {
    static final class Ratio extends Number implements Comparable<Ratio> {
        private final int top;
        private final int bottom;
        private transient int hashCode;
        private transient String text;
        private transient String proper;

        Ratio(int top, int bottom) {
            this.top = top;
            this.bottom = bottom;
        }

        Ratio times(Ratio other) {
            return new Ratio(top * other.top, bottom * other.bottom);
        }

        String proper() {
            if (proper == null) {
                proper = top / bottom + " " + top % bottom + "/" + bottom;
            }
            return proper;
        }

        @Override
        public double doubleValue() {
            return (double) top / bottom;
        }

        @Override
        public float floatValue() {
            return (float) doubleValue();
        }

        @Override
        public int intValue() {
            return top / bottom;
        }

        @Override
        public long longValue() {
            return intValue();
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Ratio && ((Ratio) o).top == top && ((Ratio) o).bottom == bottom;
        }

        @Override
        public int hashCode() {
            if (hashCode == 0) {
                hashCode = 37 * (37 * 17 + top) + bottom;
            }
            return hashCode;
        }

        @Override
        public String toString() {
            if (text == null) {
                text = top + "/" + bottom;
            }
            return text;
        }

        @Override
        public int compareTo(Ratio other) {
            return Integer.compare(top * other.bottom, other.top * bottom);
        }
    }

    static final class Span<T extends Comparable<T>> {
        private final T low;
        private final T high;
        private int hash;

        Span(T low, T high) {
            this.low = low;
            this.high = high;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Span<?> other && low.equals(other.low) && high.equals(other.high);
        }

        @Override
        public int hashCode() {
            int result = hash;
            if (result == 0) {
                result = 17;
                result = 37 * result + low.hashCode();
                result = 37 * result + high.hashCode();
                hash = result;
            }
            return result;
        }
    }

    public static void main(String[] args) {
        List<Ratio> all = new ArrayList<>(List.of(new Ratio(3, 4), new Ratio(5, 2), new Ratio(1, 3)));
        all.sort(null);
        Map<Ratio, String> names = new HashMap<>();
        for (Ratio r : all) {
            names.put(r, r.toString());
            System.out.println(r + " " + r.proper() + " " + r.doubleValue() + " " + r.intValue() + " " + r.hashCode());
        }
        Ratio product = all.get(0).times(all.get(1));
        System.out.println(product + " " + names.get(new Ratio(5, 2)) + " " + names.get(product));

        Map<Span<String>, Integer> spans = new HashMap<>();
        spans.put(new Span<>("a", "f"), 1);
        spans.put(new Span<>("g", "m"), 2);
        System.out.println(spans.get(new Span<>("a", "f")) + " " + spans.get(new Span<>("a", "g")) + " " + new Span<>("a", "f").hashCode());
    }
}
