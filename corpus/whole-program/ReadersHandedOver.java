import java.util.ArrayList;
import java.util.List;
import java.util.function.IntFunction;

/** A method of what a field holds goes to a function that may replace it, after an argument that moves on. */
public class ReadersHandedOver {
    interface Source {
        String word(int index);

        String number(int index);
    }

    static final class Words implements Source {
        private final String[] words;

        Words(String... words) {
            this.words = words;
        }

        @Override
        public String word(int index) {
            return words[index];
        }

        @Override
        public String number(int index) {
            return index + ":" + words[index].length();
        }
    }

    private final int[] places = {1, 0, 2, 1, 1, 2};
    private int at;
    private Source source = new Words("ash", "birch", "cedar tree");
    private final List<String> log = new ArrayList<>();

    private int next() {
        return places[at++];
    }

    private String read(int index, IntFunction<String> reader, String missing) {
        if (index == 0) {
            return missing;
        }
        source = new Words("oak", "yew", source.word(1));
        String read = reader.apply(index);
        log.add(read);
        return read;
    }

    public static void main(String[] args) {
        ReadersHandedOver r = new ReadersHandedOver();
        String first = r.read(r.next(), r.source::word, null);
        System.out.println(first);
        r.go();
        System.out.println(r.log + " " + r.source.word(2));
    }

    private void go() {
        String none = read(next(), source::word, "none");
        String third = read(next(), source::word, "none");
        System.out.println(none + " " + third + " " + read(next(), source::number, "none"));
        if (read(next(), source::word, "none").equals("yew")) {
            System.out.println("the second");
        }
        System.out.println(read(next(), source::number, "none"));
    }
}
