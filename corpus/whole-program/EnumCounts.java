import java.util.EnumMap;
import java.util.HashMap;
import java.util.Map;
import java.util.TreeMap;

/** Maps from an enum's constants to numbers: with and without a value for each, and with none. */
public class EnumCounts {
    enum Suit { CLUBS, HEARTS, SPADES }

    static class Tally {
        private final Map<Suit, Integer> seen = new EnumMap<>(Suit.class);
        private final Map<Suit, Long> points = new HashMap<>();
        private final Map<Suit, Integer> balance = new HashMap<>();
        private final int[] last = new int[3];
        private final double[][] table = new double[2][3];

        Tally() {
            for (Suit suit : Suit.values()) {
                points.put(suit, 10L);
            }
        }

        void add(Suit suit, int count) {
            seen.merge(suit, 1, Integer::sum);
            if (suit != null) {
                points.put(suit, points.get(suit) + count);
                balance.put(suit, balance.getOrDefault(suit, 0) - count);
                last[suit.ordinal()] = count;
                table[count % 2][suit.ordinal()] += 0.5;
            }
        }

        void include(Tally other) {
            for (Map.Entry<Suit, Integer> entry : other.seen.entrySet()) {
                seen.merge(entry.getKey(), entry.getValue(), Integer::sum);
            }
        }

        String text() {
            StringBuilder text = new StringBuilder();
            for (Map.Entry<Suit, Integer> entry : seen.entrySet()) {
                text.append(entry.getKey()).append('=').append(entry.getValue()).append(' ');
            }
            long sum = 0;
            for (Suit suit : points.keySet()) {
                sum += points.get(suit) * (suit.ordinal() + 1);
            }
            text.append(points.size()).append(':').append(sum).append(' ');
            text.append(seen.containsKey(Suit.HEARTS)).append(balance.getOrDefault(Suit.SPADES, 0));
            for (int n : last) {
                text.append(' ').append(n);
            }
            for (double[] row : table) {
                for (double cell : row) {
                    text.append(' ').append(cell);
                }
            }
            return text.toString();
        }
    }

    /** A map whose values can be zero and that is asked for its keys stays a map. */
    static String kept(Suit[] suits) {
        Map<Suit, Integer> change = new TreeMap<>();
        for (Suit suit : suits) {
            change.merge(suit, suit == Suit.CLUBS ? 0 : 1, Integer::sum);
        }
        return change + " " + change.containsKey(Suit.CLUBS) + " " + change.size();
    }

    /** An array that has two names is one array. */
    static int shared() {
        int[] one = new int[4];
        int[] two = one;
        two[1] = 5;
        int[] row = new int[2];
        int[][] rows = {row, new int[2]};
        row[0] = 7;
        return one[1] + rows[0][0];
    }

    static int digits(long number) {
        int[] counts = new int[10];
        while (number > 0) {
            counts[(int) (number % 10)]++;
            number /= 10;
        }
        int most = 0;
        for (int i = 0; i < counts.length; i++) {
            if (counts[i] > counts[most]) {
                most = i;
            }
        }
        return most;
    }

    public static void main(String[] args) {
        Tally one = new Tally();
        Tally two = new Tally();
        one.add(Suit.SPADES, 3);
        one.add(Suit.HEARTS, 4);
        two.add(Suit.HEARTS, 6);
        two.include(one);
        System.out.println(one.text());
        System.out.println(two.text());
        System.out.println(kept(new Suit[] {Suit.HEARTS, Suit.CLUBS}));
        System.out.println(shared() + " " + digits(1223334444L));
        Map<Suit, Integer> local = new HashMap<>();
        for (Suit suit : Suit.values()) {
            local.put(suit, suit.ordinal() * 2);
        }
        int sum = 0;
        for (Map.Entry<Suit, Integer> entry : local.entrySet()) {
            sum += entry.getValue() + local.get(entry.getKey());
        }
        System.out.println(sum + " " + local.containsKey(Suit.CLUBS));
    }
}
