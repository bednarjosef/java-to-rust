import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedList;
import java.util.List;
import java.util.Map;
import java.util.Queue;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

/** Loops that do nothing but put something into a new container, and what they do when that fails. */
public class CollectedByLoops {
    static class BadPart extends RuntimeException {
        BadPart(String message) {
            super(message);
        }
    }

    enum Cell { FREE, TAKEN }

    static int weight(String part) {
        if (part.isEmpty()) {
            throw new BadPart("a part without a name");
        }
        return part.length() * 10;
    }

    static List<Integer> weights(List<String> parts) {
        List<Integer> weights = new ArrayList<>();
        for (String part : parts) {
            weights.add(weight(part));
        }
        return weights;
    }

    static Map<Integer, String> floors(int count) {
        Map<Integer, String> floors = new TreeMap<>();
        for (int i = 1; i <= count; i++) {
            floors.put(i * 100, "floor " + i);
        }
        return floors;
    }

    static Set<Integer> rests(int upTo) {
        Set<Integer> rests = new TreeSet<>();
        for (int i = upTo; i > 0; i--) {
            rests.add(i * i % 7);
        }
        return rests;
    }

    static Queue<Integer> line(int[] numbers) {
        Queue<Integer> line = new LinkedList<>();
        for (int number : numbers) {
            line.add(number * 2);
        }
        return line;
    }

    static double[] softened(double[] sounds, double by) {
        double[] soft = new double[sounds.length];
        for (int i = 0; i < sounds.length; i++) {
            double less = sounds[i] * by;
            soft[i] = less / (1 + Math.abs(less));
        }
        return soft;
    }

    /** Each looks at the one before: this stays a loop. */
    static long[] sums(int[] numbers) {
        long[] sums = new long[numbers.length + 1];
        for (int i = 0; i < numbers.length; i++) {
            sums[i + 1] = sums[i] + numbers[i];
        }
        return sums;
    }

    static List<List<Cell>> hall(int rows, int seats) {
        List<List<Cell>> hall = new ArrayList<>();
        for (int i = 0; i < rows; i++) {
            List<Cell> row = new ArrayList<>();
            for (int j = 0; j < seats; j++) {
                row.add(Cell.FREE);
            }
            hall.add(row);
        }
        hall.get(1).set(0, Cell.TAKEN);
        return hall;
    }

    static Integer total(String text) {
        try {
            List<Integer> all = new ArrayList<>();
            for (String part : text.split(",")) {
                all.add(Integer.parseInt(part.trim()));
            }
            int total = 0;
            for (int number : all) {
                total += number;
            }
            return total;
        } catch (NumberFormatException e) {
            return null;
        }
    }

    static int numberOr(String text, int other) {
        int number;
        try {
            number = Integer.parseInt(text);
        } catch (NumberFormatException e) {
            number = other + text.length();
        }
        return number * 2;
    }

    public static void main(String[] args) {
        System.out.println(weights(List.of("saw", "nail")) + " " + floors(3) + " " + rests(5));
        Queue<Integer> line = line(new int[] {1, 2, 3});
        line.poll();
        line.add(9);
        System.out.println(line);
        System.out.println(Arrays.toString(softened(new double[] {0.5, -3, 8}, 0.5)));
        System.out.println(Arrays.toString(sums(new int[] {4, 5, 6})) + " " + hall(2, 3));
        System.out.println(total("1, 2,3") + " " + total("1,x") + " " + numberOr("21", 4) + " " + numberOr("abc", 4));
        try {
            weights(List.of("saw", ""));
        } catch (BadPart e) {
            System.out.println("not weighed: " + e.getMessage());
        }
    }
}
