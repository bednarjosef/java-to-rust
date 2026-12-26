import java.util.*;
import java.util.function.*;
import java.util.stream.*;

public class StreamsGiven {
    enum Side { LEFT, RIGHT }

    private static IntStream up() {
        return IntStream.iterate(0, i -> i + 1).limit(8);
    }

    private static IntStream down() {
        return IntStream.iterate(7, i -> i - 1).limit(8);
    }

    static String show(Side side) {
        StringBuilder sb = new StringBuilder();
        final Supplier<IntStream> rows = side == Side.LEFT ? StreamsGiven::down : StreamsGiven::up;
        final Supplier<IntStream> columns = side == Side.LEFT ? StreamsGiven::up : StreamsGiven::down;
        rows.get().forEach(i -> {
            columns.get().forEach(n -> sb.append((char) ('a' + (i * n) % 26)));
            sb.append("\n");
        });
        return sb.toString();
    }

    static Stream<String> words(String text) {
        return Arrays.stream(text.split(" ")).filter(w -> !w.isEmpty());
    }

    public static void main(String[] args) {
        System.out.print(show(Side.LEFT));
        System.out.print(show(Side.RIGHT));
        words("a bc  def g").map(String::toUpperCase).forEach(System.out::println);
        System.out.println(words("x yy  zzz").count());
        Function<String, Stream<String>> cut = args.length > 0 ? StreamsGiven::words : t -> Stream.of(t, t);
        System.out.println(cut.apply("one two").collect(Collectors.toList()));
    }
}
