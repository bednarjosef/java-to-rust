import java.util.*;

/** Looks up what can be null in containers that have no null in them. */
public class AbsentKeysLookedUp {
    static String name(int n) {
        return n > 1 ? "a" : null;
    }

    static Integer number(int n) {
        return n > 1 ? n : null;
    }

    public static void main(String[] args) {
        List<Integer> numbers = new ArrayList<>(List.of(1, 2));
        List<String> names = new ArrayList<>(List.of("a", "b"));
        Map<String, Integer> ages = new HashMap<>();
        ages.put("a", 1);
        Set<String> seen = new HashSet<>(names);
        Deque<String> queue = new ArrayDeque<>(names);
        for (int i = 0; i < 3; i++) {
            Integer n = number(i);
            String s = name(i);
            System.out.println(numbers.contains(n) + " " + numbers.indexOf(n) + " " + numbers.lastIndexOf(n) + " " + names.contains(s) + " " + names.indexOf(s));
            System.out.println(ages.containsKey(s) + " " + ages.get(s) + " " + ages.containsValue(n) + " " + ages.getOrDefault(s, 5) + " " + seen.contains(s) + " " + queue.contains(s));
            System.out.println(names.remove(s) + " " + seen.remove(s) + " " + ages.remove(s) + " " + queue.remove(s) + " " + numbers.remove(n));
        }
        System.out.println(numbers.contains(null) + " " + numbers.indexOf(null) + " " + names.lastIndexOf(null) + " " + seen.contains(null) + " " + seen.remove(null) + " " + names.remove(null));
        System.out.println(ages.containsKey(null) + " " + ages.get(null) + " " + ages.containsValue(null) + " " + ages.getOrDefault(null, 5) + " " + ages.remove(null) + " " + queue.contains(null));
        List<String> some = new ArrayList<>(Arrays.asList("a", null));
        System.out.println(some.contains(null) + " " + some.indexOf(null) + " " + some.contains("b") + " " + Objects.hashCode(null) + " " + Objects.equals(null, null));
    }
}
