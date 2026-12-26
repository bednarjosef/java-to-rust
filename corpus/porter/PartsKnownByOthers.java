import java.util.*;

public class PartsKnownByOthers {
    /** Where a unit is: what the grid and the others see of it. */
    static class View {
        private final int size;
        private int x;
        private int y;
        private boolean hidden;

        View(int x, int y, int size) { this.x = x; this.y = y; this.size = size; }

        int x() { return x; }
        int y() { return y; }
        void move(int dx, int dy) { x += dx; y += dy; }
        int far(View o) { return Math.abs(x - o.x) + Math.abs(y - o.y) - size - o.size; }
        void hide(boolean on) { hidden = on; }
        boolean seen() { return !hidden; }
    }

    static class Aim {
        private View at;
        private int shots;
        private final List<View> before = new ArrayList<>();

        void take(View next) {
            if (at == next) return;
            if (at != null) before.add(at);
            at = next;
            shots = 0;
        }

        View at() { return at; }
        void shoot() { shots++; }
    }

    static class Life {
        private int points;
        Life(int points) { this.points = points; }
        boolean hit(int n) { points = Math.max(0, points - n); return points == 0; }
        boolean over() { return points == 0; }
    }

    static abstract class Unit {
        protected final String name;
        protected final View view;
        protected final Aim aim = new Aim();
        protected final Life life;

        Unit(String name, View view, int points) {
            this.name = name;
            this.view = view;
            this.life = new Life(points);
        }

        abstract void act(Grid grid);

        View view() { return view; }
        Life life() { return life; }
    }

    static class Walker extends Unit {
        Walker(String name, int x, int y) { super(name, new View(x, y, 1), 9); }

        @Override void act(Grid grid) {
            View near = grid.nearest(view);
            aim.take(near);
            if (near == null) return;
            if (view.far(near) > 1) {
                view.move(Integer.signum(near.x() - view.x()), Integer.signum(near.y() - view.y()));
            } else {
                aim.shoot();
                grid.strike(near, 2, this);
            }
        }
    }

    static class Tower extends Unit {
        Tower(String name, int x, int y) { super(name, new View(x, y, 3), 30); }

        @Override void act(Grid grid) {
            if (aim.at() == null || !aim.at().seen()) aim.take(grid.nearest(view));
            View at = aim.at();
            if (at != null && view.far(at) < 6) {
                aim.shoot();
                grid.strike(at, 1, this);
            }
        }
    }

    static class Grid {
        private final List<View> views = new ArrayList<>();
        private final Map<View, Unit> known = new HashMap<>();
        private final List<Unit> units = new ArrayList<>();
        private View last;

        void add(Unit u) {
            units.add(u);
            views.add(u.view());
            known.put(u.view(), u);
        }

        View nearest(View from) {
            View best = null;
            for (View v : views) {
                if (v == from || !v.seen()) continue;
                if (best == null || from.far(v) < from.far(best)) best = v;
            }
            return best;
        }

        void strike(View at, int n, Unit by) {
            Unit u = known.get(at);
            last = at;
            if (u.life().hit(n)) {
                at.hide(true);
                views.remove(at);
                System.out.println(by.name + " beats " + u.name + " at " + at.x() + "," + at.y());
            }
        }

        void round() {
            for (Unit u : units) {
                if (!u.life().over()) u.act(this);
            }
        }
    }

    public static void main(String[] args) {
        Grid grid = new Grid();
        grid.add(new Tower("tower", 10, 10));
        grid.add(new Walker("ann", 0, 0));
        grid.add(new Walker("bo", 4, 1));
        grid.add(new Walker("cy", 22, 9));
        for (int i = 0; i < 40; i++) grid.round();
        for (Unit u : grid.units) {
            View at = u.aim.at();
            System.out.println(u.name + " " + u.view().x() + " " + u.view().y() + " " + u.life().points + " "
                + u.aim.shots + " " + u.aim.before.size() + " " + (at == null ? "nobody" : grid.known.get(at).name)
                + (u.view() == grid.last ? " last" : ""));
        }
    }
}
