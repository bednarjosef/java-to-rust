import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import java.util.function.ToIntFunction;

/** Functions that are kept, and that change what they are called with. */
public class FunctionsThatChangeWhatTheyGet {
    static class Machine {
        final Deque<Integer> stack = new ArrayDeque<>();
        int steps;

        void push(int n) {
            stack.push(n);
        }

        int pop() {
            steps++;
            return stack.pop();
        }
    }

    static class Report {
        private final List<Consumer<StringBuilder>> parts = new ArrayList<>();

        Report add(Consumer<StringBuilder> part) {
            parts.add(part);
            return this;
        }

        Report line(String text) {
            return add(out -> out.append(text).append('\n'));
        }

        String text() {
            StringBuilder out = new StringBuilder();
            for (Consumer<StringBuilder> part : parts) {
                part.accept(out);
            }
            return out.toString();
        }
    }

    static final Map<String, Consumer<Machine>> COMMANDS = new LinkedHashMap<>();

    static {
        COMMANDS.put("+", m -> m.push(m.pop() + m.pop()));
        COMMANDS.put("*", m -> m.push(m.pop() * m.pop()));
        COMMANDS.put("dup", m -> {
            int top = m.pop();
            m.push(top);
            m.push(top);
        });
        COMMANDS.put("drop", Machine::pop);
    }

    static String run(String program) {
        Machine machine = new Machine();
        for (String word : program.split(" ")) {
            Consumer<Machine> command = COMMANDS.get(word);
            if (command != null) {
                command.accept(machine);
            } else {
                machine.push(Integer.parseInt(word));
            }
        }
        return machine.stack + " in " + machine.steps;
    }

    static void swap(int[] a, int i) {
        int t = a[i];
        a[i] = a[i + 1];
        a[i + 1] = t;
    }

    static void each(int[] a, BiConsumer<int[], Integer> step) {
        for (int i = 0; i + 1 < a.length; i++) {
            step.accept(a, i);
        }
    }

    public static void main(String[] args) {
        System.out.println(run("1 2 + dup *") + " " + run("7 dup drop 6 *"));

        Report report = new Report().line("first").add(out -> out.insert(0, "> ")).line("second");
        System.out.print(report.text());

        int[] numbers = {5, 1, 4, 2};
        each(numbers, FunctionsThatChangeWhatTheyGet::swap);
        each(numbers, (a, i) -> a[i] += a[i + 1]);
        for (int n : numbers) {
            System.out.print(n + " ");
        }
        System.out.println();

        List<ToIntFunction<List<Integer>>> takers = new ArrayList<>();
        takers.add(list -> list.remove(0));
        takers.add(list -> list.remove(list.size() - 1));
        takers.add(List::size);
        List<Integer> list = new ArrayList<>(List.of(3, 6, 9, 12));
        for (int round = 0; round < 2; round++) {
            for (ToIntFunction<List<Integer>> taker : takers) {
                System.out.print(taker.applyAsInt(list) + " ");
            }
        }
        System.out.println(list);
    }
}
