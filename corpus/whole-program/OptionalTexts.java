import java.util.*;
import java.util.stream.*;

public class OptionalTexts {
    public static void main(String[] args) {
        Optional<Integer> a = Optional.of(5);
        Optional<String> b = Optional.empty();
        OptionalInt c = IntStream.of(1, 2).max();
        OptionalDouble d = IntStream.of(1, 2).average();
        System.out.println(a + " " + b);
        System.out.println(a);
        System.out.println(c);
        System.out.println("x" + d + String.valueOf(c));
        System.out.println(IntStream.empty().max());
    }
}
