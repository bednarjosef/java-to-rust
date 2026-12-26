import java.util.*;
import java.util.stream.*;

/** Iterators that methods are given, under the name that says what they are. */
public class PassedIterators {
    static String join(Iterator<?> iterator, String separator) {
        if (iterator == null) {
            return null;
        }
        if (!iterator.hasNext()) {
            return "";
        }
        return of(iterator).map(String::valueOf).collect(Collectors.joining(separator));
    }

    static String join(Iterable<?> iterable, String separator) {
        return iterable != null ? join(iterable.iterator(), separator) : null;
    }

    static <E> Stream<E> of(Iterator<E> iterator) {
        return StreamSupport.stream(Spliterators.spliteratorUnknownSize(iterator, Spliterator.ORDERED), false);
    }

    static int longest(Iterator<String> iterator) {
        int longest = 0;
        while (iterator.hasNext()) {
            longest = Math.max(longest, iterator.next().length());
        }
        return longest;
    }

    public static void main(String[] args) {
        System.out.println(join(List.of("x", "y", "z"), ", "));
        System.out.println(join(new TreeSet<>(Set.of(3, 1, 2)), "-"));
        System.out.println("[" + join(new ArrayList<String>(), ", ") + "]");
        System.out.println(longest(List.of("one", "three", "four").iterator()));
    }
}
