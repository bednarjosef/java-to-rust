import java.util.*;

/** What has to be found, with the words for when it is not. */
public class FoundOrNoUse {
    record Part(String name, int weight) {}

    private final List<Part> parts = new ArrayList<>();

    Part part(String name) {
        return parts.stream()
            .filter(p -> p.name().equals(name))
            .findFirst()
            .orElseThrow(() -> new IllegalArgumentException("no such part"));
    }

    int heaviest() {
        return parts.stream().mapToInt(Part::weight).max().orElseThrow(() -> new IllegalStateException("no parts"));
    }

    static int half(int n) {
        return Optional.of(n).filter(x -> x % 2 == 0).map(x -> x / 2)
            .orElseThrow(() -> new ArithmeticException("odd: " + n));
    }

    public static void main(String[] args) {
        FoundOrNoUse all = new FoundOrNoUse();
        all.parts.add(new Part("wheel", 12));
        all.parts.add(new Part("frame", 40));
        System.out.println(all.part("frame").weight() + " " + all.heaviest() + " " + half(18));
        System.out.println(half(all.part("wheel").weight()));
        System.exit(half(7));
    }
}
