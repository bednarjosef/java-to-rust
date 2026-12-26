import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Things with maps and sets in them, as keys of other maps, and lists that lose a part. */
public class KeysWithMaps {
    record Recipe(String name, Map<String, Integer> parts) {}

    record Tags(Set<String> all, int rank) {}

    static class Stack extends ArrayList<String> {
        @Override
        public void removeRange(int from, int to) {
            super.removeRange(from, to);
        }

        String[] last(int n) {
            int size = size();
            String[] out = subList(size - n, size).toArray(new String[n]);
            removeRange(size - n, size);
            return out;
        }
    }

    static int[] joined(int[] a, int[] b) {
        int[] out = new int[a.length + b.length];
        System.arraycopy(a, 0, out, 0, a.length);
        System.arraycopy(b, 0, out, a.length, b.length);
        return out;
    }

    public static void main(String[] args) {
        Map<Recipe, Integer> prices = new HashMap<>();
        Map<String, Integer> bread = new HashMap<>();
        bread.put("flour", 500);
        bread.put("water", 300);
        prices.put(new Recipe("bread", bread), 4);
        prices.put(new Recipe("soup", Map.of("water", 900)), 6);
        Map<String, Integer> same = new HashMap<>();
        same.put("water", 300);
        same.put("flour", 500);
        System.out.println(prices.get(new Recipe("bread", same)) + " " + prices.get(new Recipe("bread", Map.of("water", 300))));
        Set<Tags> tags = new HashSet<>();
        tags.add(new Tags(new HashSet<>(List.of("a", "b")), 1));
        tags.add(new Tags(new HashSet<>(List.of("b", "a")), 1));
        tags.add(new Tags(new HashSet<>(List.of("b")), 1));
        System.out.println(tags.size());

        Stack stack = new Stack();
        stack.addAll(List.of("one", "two", "three", "four", "five"));
        String[] gone = stack.last(2);
        System.out.println(String.join("+", gone) + " " + stack);
        List<Integer> numbers = new ArrayList<>(Arrays.asList(1, 2, 3, 4, 5, 6, 7));
        numbers.subList(2, 4).clear();
        System.out.println(numbers);
        numbers.subList(3, numbers.size()).clear();
        System.out.println(numbers);
        System.out.println(Arrays.toString(joined(joined(new int[] {1, 2}, new int[] {3}), new int[] {4, 5})));
    }
}
