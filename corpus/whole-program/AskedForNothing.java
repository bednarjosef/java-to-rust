import java.util.ArrayList;
import java.util.List;

public class AskedForNothing {
    static class Options {
        private final List<String> names = new ArrayList<>();
        private int asked;

        boolean has(String name) {
            asked++;
            return names.contains(name);
        }

        boolean lacks(String name) {
            return !has(name);
        }
    }

    static class Writer {
        final Options options;
        private boolean lines;
        private boolean first;
        private boolean both;

        Writer(Options options, String name) {
            this.options = options;
            lines = options.lacks("custom") || options.has("lines");
            first = name != null || options.has("first");
            both = options.has("custom") && options.has("lines");
        }

        String write(String text) {
            return options.asked + ":" + text;
        }
    }

    public static void main(String[] args) {
        Options options = new Options();
        System.out.println(new Writer(options, null).write("a"));
        options.names.add("custom");
        System.out.println(new Writer(options, "b").write("b"));
        System.out.println(new Writer(options, null).write("c"));
    }
}
