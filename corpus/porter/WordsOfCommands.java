import java.util.*;

/** Commands from lines that are put together as the program runs. */
public class WordsOfCommands {
    static final class Words {
        private final String line;
        private int at;

        Words(String line) { this.line = line; }

        String next() {
            while (at < line.length() && line.charAt(at) == ' ') at++;
            if (at == line.length()) return null;
            int start = at;
            if (line.charAt(at) == '"') {
                int end = line.indexOf('"', at + 1);
                if (end < 0) end = line.length();
                at = Math.min(end + 1, line.length());
                return line.substring(start + 1, end);
            }
            while (at < line.length() && line.charAt(at) != ' ') at++;
            return line.substring(start, at);
        }

        String rest() { return line.substring(at).trim(); }
    }

    static class Command {
        final String name;
        final List<String> arguments;
        Command(String name, List<String> arguments) { this.name = name; this.arguments = arguments; }
    }

    static class Shell {
        private final List<String> lines;
        private final Map<String, String> known = new TreeMap<>();
        private int line;

        Shell(List<String> lines) { this.lines = lines; }

        Command read() {
            if (line == lines.size()) return null;
            Words words = new Words(lines.get(line++));
            String name = words.next();
            if (name == null) return read();
            List<String> arguments = new ArrayList<>();
            for (String word = words.next(); word != null; word = words.next()) arguments.add(word);
            return new Command(name, arguments);
        }

        void run() {
            for (Command c = read(); c != null; c = read()) {
                switch (c.name) {
                    case "set" -> known.put(c.arguments.get(0), c.arguments.get(1));
                    case "say" -> {
                        StringBuilder said = new StringBuilder();
                        for (String a : c.arguments) said.append(known.getOrDefault(a, a)).append(' ');
                        System.out.println(said.toString().trim());
                    }
                    default -> System.out.println("line " + line + ": no " + c.name);
                }
            }
        }
    }

    static List<String> script(int times) {
        List<String> lines = new ArrayList<>();
        lines.add("set who \"the whole world\"");
        for (int i = 0; i < times; i++) {
            lines.add("say hello " + (i % 2 == 0 ? "who" : "you") + "  " + i);
            lines.add("");
        }
        lines.add("go  away");
        return lines;
    }

    public static void main(String[] args) {
        List<String> lines = script(3);
        new Shell(lines).run();
        int letters = 0;
        for (String line : lines) letters += line.length();
        System.out.println(letters + " letters in " + lines.size() + " lines");
        Words words = new Words(lines.get(0));
        words.next();
        System.out.println(words.rest());
    }
}
