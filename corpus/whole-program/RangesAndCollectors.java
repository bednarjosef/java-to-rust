import java.util.*;
import java.util.stream.*;

// Parts of sorted maps and sets, walks from the last key to the first, and collectors that sort
// out, fold, or do something with what they collected.
public class RangesAndCollectors {
    record Person(String name, String city, int age) {}

    static final List<Person> PEOPLE = List.of(new Person("Ada", "Oslo", 36), new Person("Bo", "Rome", 17),
            new Person("Cy", "Oslo", 12), new Person("Di", "Rome", 58), new Person("Ed", "Bern", 40));

    static void maps() {
        TreeMap<Integer, String> prices = new TreeMap<>();
        for (int i = 1; i <= 6; i++) {
            prices.put(i * 10, "p" + i);
        }
        System.out.println(prices.headMap(30, true) + " " + prices.tailMap(40, false) + " " + prices.subMap(20, 40));
        System.out.println(prices.subMap(20, false, 40, true).size());
        for (Map.Entry<Integer, String> e : prices.descendingMap().entrySet()) {
            System.out.print(e.getKey() + "=" + e.getValue() + " ");
        }
        System.out.println();
        for (int k : prices.descendingKeySet()) {
            System.out.print(k + " ");
        }
        System.out.println();
        Map.Entry<Integer, String> below = prices.lowerEntry(20);
        Map.Entry<Integer, String> above = prices.higherEntry(60);
        System.out.println(below.getKey() + " " + (above == null) + " " + prices.pollLastEntry().getValue() + " " + prices.size());
        TreeMap<String, Integer> names = new TreeMap<>(Map.of("ann", 1, "bob", 2, "cat", 3, "dan", 4));
        System.out.println(names.subMap("b", "d") + " " + names.headMap("bob", true) + " " + names.tailMap("bob", false));
    }

    static void sets() {
        TreeSet<Integer> s = new TreeSet<>(List.of(5, 1, 9, 3, 7));
        System.out.println(s.subSet(3, 7) + " " + s.subSet(3, true, 7, true) + " " + s.headSet(5, true) + " " + s.tailSet(5, false));
        StringBuilder down = new StringBuilder();
        for (int x : s.descendingSet()) {
            down.append(x);
        }
        System.out.println(down + " " + s.descendingSet().stream().limit(2).toList());
    }

    static void collectors() {
        int count = PEOPLE.stream().collect(Collectors.collectingAndThen(Collectors.toList(), List::size));
        System.out.println(count);
        Map<String, List<String>> grown = new TreeMap<>(PEOPLE.stream().collect(Collectors.groupingBy(Person::city,
                Collectors.filtering(p -> p.age() >= 18, Collectors.mapping(Person::name, Collectors.toList())))));
        System.out.println(grown);
        TreeMap<String, Integer> ages = PEOPLE.stream().collect(Collectors.groupingBy(Person::city, TreeMap::new,
                Collectors.reducing(0, Person::age, Integer::sum)));
        System.out.println(ages);
        int all = PEOPLE.stream().map(Person::age).collect(Collectors.reducing(0, Integer::max));
        System.out.println(all + " " + PEOPLE.stream().collect(Collectors.averagingLong(Person::age)));
        System.out.println(PEOPLE.stream().flatMapToInt(p -> p.name().chars()).filter(c -> c == 'a').count());
        System.out.println(IntStream.rangeClosed(1, 10).parallel().sum() + " " + PEOPLE.parallelStream().mapToInt(Person::age).sum());
    }

    static String greet(String name) {
        return "hi " + Objects.requireNonNullElse(name, "you") + " " + Objects.toString(name, "-");
    }

    public static void main(String[] args) {
        maps();
        sets();
        collectors();
        System.out.println(greet("Ada") + ", " + greet(null));
        List<Integer> list = new ArrayList<>(List.of(1, 2, 3, 4, 5));
        Collections.rotate(list, 2);
        System.out.print(list);
        Collections.rotate(list, -1);
        System.out.print(list);
        System.out.print(Collections.disjoint(list, List.of(7, 8)) + " " + Collections.disjoint(list, Set.of(1)));
        Collections.fill(list, 0);
        System.out.println(list + " " + Collections.singleton(4) + Collections.singletonMap("k", 1));
        int[] a = {4, 5, 6, 7};
        System.out.println(Arrays.stream(a, 1, 3).sum() + " " + Math.ceilDiv(7, 2) + " " + Math.absExact(-3));
        Optional<Person> old = PEOPLE.stream().filter(p -> p.age() > 90).findFirst();
        System.out.println(old.or(() -> Optional.of(PEOPLE.get(1))).get().name());
        System.out.println(String.valueOf(new char[] {'a', 'b', 'c', 'd'}, 1, 2) + " " + Boolean.logicalAnd(true, a[0] > 3));
        double r = Math.random();
        System.out.println((r >= 0 && r < 1) + " " + (System.getenv("NO_SUCH_NAME_HERE") == null));
    }
}
