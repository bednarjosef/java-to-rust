import java.util.ArrayList;
import java.util.BitSet;
import java.util.List;

/** A matcher that takes the set of its builder, one that starts with a copy, and a list that goes the same way. */
public class SetsHandedOver {
    static final class Matcher {
        private final BitSet set;

        private Matcher(Builder builder) {
            this.set = builder.set;
        }

        boolean matches(char c) {
            return set.get(c);
        }

        Builder newBuilder() {
            return new Builder((BitSet) set.clone());
        }

        static Builder builder() {
            return new Builder(new BitSet());
        }

        static Builder builder(Matcher matcher) {
            return new Builder((BitSet) matcher.set.clone());
        }

        String of(String text) {
            StringBuilder out = new StringBuilder();
            for (int i = 0; i < text.length(); i++) {
                if (matches(text.charAt(i))) {
                    out.append(text.charAt(i));
                }
            }
            return out.toString();
        }
    }

    static final class Builder {
        private final BitSet set;

        private Builder(BitSet set) {
            this.set = set;
        }

        Builder c(char c) {
            if (c > 127) {
                throw new IllegalArgumentException("only for characters of ASCII, not " + (int) c);
            }
            set.set(c);
            return this;
        }

        Builder anyOf(String all) {
            for (int i = 0; i < all.length(); i++) {
                c(all.charAt(i));
            }
            return this;
        }

        Builder range(char from, char to) {
            for (char c = from; c <= to; c++) {
                c(c);
            }
            return this;
        }

        Matcher build() {
            return new Matcher(this);
        }
    }

    static final class Route {
        private final List<String> stops;
        private final int cost;

        private Route(Plan plan, int cost) {
            stops = plan.stops;
            this.cost = cost;
        }

        @Override
        public String toString() {
            return String.join(" > ", stops) + " for " + cost;
        }
    }

    static final class Plan {
        private final List<String> stops = new ArrayList<>();

        Plan by(String stop) {
            stops.add(stop);
            return this;
        }

        Route route(int each) {
            return new Route(this, each * stops.size());
        }
    }

    private static final Matcher SPECIAL = Matcher.builder().anyOf("*_[]").c('!').build();
    private static final Matcher DIGITS = Matcher.builder().range('0', '9').build();

    public static void main(String[] args) {
        String text = "[A link](of 24*7) with _more_ than 3 signs!";
        System.out.println(SPECIAL.of(text));
        System.out.println(DIGITS.of(text));
        Matcher both = SPECIAL.newBuilder().range('0', '4').build();
        System.out.println(both.of(text) + " " + SPECIAL.matches('4') + " " + both.matches('4'));
        Builder builder = Matcher.builder(DIGITS);
        builder.anyOf("ghi");
        Matcher named = builder.build();
        System.out.println(named.of(text));
        try {
            Matcher.builder().c('\u00e9');
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(new Plan().by("Mill").by("Bridge").by("Church").route(4));
        Plan plan = new Plan();
        for (String stop : List.of("Harbour", "Station")) {
            plan.by(stop);
        }
        System.out.println(plan.route(3));
    }
}
