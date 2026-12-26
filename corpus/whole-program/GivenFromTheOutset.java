import java.util.ArrayList;
import java.util.List;

/** Objects that are made empty, and given what they have by one call after the other. */
public class GivenFromTheOutset {
    static class View {
        private String name;
        private String kind;
        private String note;
        private int side;
        private int turn = 5;
        private List<String> tags = new ArrayList<>();

        void setName(String name) { this.name = name; }
        String getName() { return name; }
        void setKind(String kind) { this.kind = kind; }
        void setNote(String note) { this.note = note; }
        void setSide(int side) { this.side = side; }
        void setTurn(int turn) { this.turn = turn; }
        void setTags(List<String> tags) { this.tags = tags; }

        String show() {
            return kind + " " + name + " of " + side + "/" + turn + (note == null ? "" : " (" + note + ")") + tags;
        }
    }

    static class Shape {
        String colour;
        int corners;
    }

    static class Box extends Shape {
        int width;
        int height;

        Box(int width) {
            this.width = width;
        }

        public String toString() {
            return colour + " box " + width + "x" + height + " with " + corners;
        }
    }

    /** What is counted when it is asked for: the order of the calls shows. */
    static class Counter {
        private int count;

        int next() {
            return ++count;
        }

        int count() {
            return count;
        }
    }

    static class Ticket {
        int first;
        int second;
        int seen;
    }

    private final List<View> views = new ArrayList<>();
    private final Counter counter = new Counter();

    View tower(String name, int side) {
        View view = new View();
        view.setName(name + counter.next());
        view.setKind("tower");
        view.setSide(side);
        views.add(view);
        view.setTurn(side * 10);
        return view;
    }

    View unit(String name, List<String> tags) {
        View view = new View();
        int side = tags.size() % 2;
        String kind = side == 0 ? "flyer" : "walker";
        view.setSide(side);
        view.setKind(kind);
        view.setTags(tags);
        view.setName(name);
        view.setNote("fast");
        views.add(view);
        return view;
    }

    Ticket ticket(boolean late) {
        Ticket t = new Ticket();
        if (late) {
            counter.next();
        }
        t.first = counter.next();
        t.second = counter.next();
        t.seen = counter.count();
        return t;
    }

    static Box box(int width, String colour) {
        Box box = new Box(width);
        box.colour = colour;
        box.height = width * 2;
        box.corners = 4;
        return box;
    }

    public static void main(String[] args) {
        GivenFromTheOutset board = new GivenFromTheOutset();
        board.tower("Tower", 0);
        board.unit("Giant", List.of("big", "slow", "strong"));
        board.unit("Bat", List.of("small", "quick")).setNote(null);
        board.tower("Keep", 1);
        for (View view : board.views) {
            System.out.println(view.show());
        }
        for (boolean late : new boolean[] {false, true}) {
            Ticket t = board.ticket(late);
            System.out.println(t.first + " " + t.second + " " + t.seen);
        }
        Box own = new Box(3);
        own.colour = "red";
        own.corners = 4;
        own.height = own.width + own.corners;
        System.out.println(own + ", " + box(2, "blue"));
    }
}
