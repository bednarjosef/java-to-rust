import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.IntStream;
import java.util.stream.Stream;

/** A stream that has a name runs where something asks for what it gives, and not before. */
public class StreamsThatWait {
    private final List<String> log = new ArrayList<>();
    private int factor = 2;

    private int times(int n) {
        log.add("times " + n);
        return n * factor;
    }

    void steps(List<Integer> numbers) {
        Stream<Integer> scaled = numbers.stream().map(this::times);
        log.add("ready");
        factor = 10;
        numbers.add(7);
        List<Integer> all = scaled.collect(Collectors.toList());
        log.add("done");
        System.out.println(all + " " + log);
        log.clear();
    }

    void first(List<Integer> numbers) {
        Stream<Integer> big = numbers.stream().filter(n -> times(n) > 30);
        log.add("ready");
        System.out.println(big.findFirst().orElse(-1) + " " + log);
        log.clear();
    }

    static void changed() {
        int[] base = {10};
        IntStream moved = IntStream.of(1, 2, 3).map(n -> n + base[0]);
        base[0] = 100;
        System.out.println(moved.sum());
        List<String> names = new ArrayList<>(List.of("ann", "bo"));
        Stream<String> longNames = names.stream().filter(n -> n.length() > 2);
        names.add("cyd");
        names.set(0, "al");
        System.out.println(longNames.collect(Collectors.joining(",")));
    }

    public static void main(String[] args) {
        StreamsThatWait s = new StreamsThatWait();
        s.steps(new ArrayList<>(List.of(1, 2, 3)));
        s.first(List.of(2, 4, 6, 8));
        changed();
        s.steps(new ArrayList<>(List.of(4)));
        s.first(List.of(9, 1));
        changed();
    }
}
