import java.util.ArrayList;
import java.util.List;

/** Something that a function is given twice: by itself, and within another object that keeps it. */
public class SharedNotes {
    static class Notes {
        final List<String> lines = new ArrayList<>();
        int budget;

        Notes(int budget) {
            this.budget = budget;
        }

        boolean write(String line) {
            if (budget == 0) {
                return false;
            }
            budget--;
            lines.add(line);
            return true;
        }
    }

    static class Chain {
        final Notes notes;
        final String name;
        int links;

        Chain(String name, Notes notes) {
            this.name = name;
            this.notes = notes;
        }

        void link(int size) {
            links++;
            notes.write(name + links + ":" + size);
        }
    }

    static class Walker {
        int at;

        Notes notes() {
            return new Notes(3 + at);
        }

        Chain chain(Notes notes) {
            return new Chain("c" + at, notes);
        }

        void walk() {
            Notes notes = notes();
            move(notes, chain(notes), 2);
            for (String line : notes.lines) {
                System.out.println(line);
            }
            System.out.println(notes.budget + " left, at " + at);
        }

        private void move(Notes notes, Chain chain, int steps) {
            for (int i = 0; i < steps; i++) {
                at += notes.budget;
                if (notes.write("step " + at)) {
                    chain.link(notes.lines.size());
                }
            }
            if (chain.links > 1) {
                chain.link(-1);
            }
        }
    }

    public static void main(String[] args) {
        Walker walker = new Walker();
        for (int i = 0; i < 3; i++) {
            walker.walk();
        }
    }
}
