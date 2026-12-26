import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that get their names from whoever makes them, and some that can stay without one. */
public class NamedAfterwards {
    static final class View {
        private String name;
        private String owner;
        private int side;
        private int height;

        void setName(String name) {
            this.name = name;
        }

        void setOwner(String owner) {
            this.owner = owner;
        }

        String describe() {
            String of = owner != null ? " of " + owner : "";
            return name + of + " on " + side + " at " + height;
        }
    }

    static final class Effect {
        final View view;
        final int id;

        Effect(int id, int side) {
            this.id = id;
            View made = new View();
            made.side = side;
            made.height = id * 10;
            this.view = made;
        }
    }

    static final class Label {
        private String text;

        void setText(String text) {
            this.text = text;
        }

        @Override
        public String toString() {
            return "<" + text + ">";
        }
    }

    private final List<View> views = new ArrayList<>();
    private final Map<String, Integer> counts = new HashMap<>();
    private int made;

    View tower(String name, int side) {
        View view = new View();
        view.side = side;
        if (side > 1) {
            view.height = lift(view, side);
        }
        view.setName(name);
        views.add(view);
        return view;
    }

    int lift(View view, int by) {
        made++;
        return view.side * by;
    }

    Effect effect(int id) {
        Effect effect = new Effect(id, id % 2);
        effect.view.setName("effect_" + id);
        views.add(effect.view);
        return effect;
    }

    void count(String name) {
        counts.merge(name.toLowerCase(), 1, Integer::sum);
    }

    String refuse(String name, int most) {
        return views.size() > most ? name + " is one too many" : name + " is fine";
    }

    public static void main(String[] args) {
        NamedAfterwards all = new NamedAfterwards();
        all.tower("King", 0).setOwner("blue");
        View princess = all.tower("Princess", 3);
        Effect poison = all.effect(7);
        all.effect(4).view.setOwner("red");
        for (View view : all.views) {
            System.out.println(view.describe());
            all.count(view.name);
        }
        all.count(princess.name);
        System.out.println(all.counts.get("princess") + " " + all.counts.get("king") + " " + all.made);
        System.out.println(all.refuse(poison.view.name, 3) + ", " + all.refuse(princess.name, 4));
        Label empty = new Label();
        System.out.println(empty);
        empty.setText("full");
        System.out.println(empty + " " + poison.id);
    }
}
