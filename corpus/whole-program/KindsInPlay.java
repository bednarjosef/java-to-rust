import java.util.*;
/** Kinds of things in a game: what each has by itself changes as it is found by its number. */
public class KindsInPlay {
    static abstract class Entity {
        final String name; int x; Entity target;
        Entity(String name, int x) { this.name = name; this.x = x; }
        abstract void tick(Arena arena);
        boolean alive() { return true; }
    }
    static class Shot extends Entity {
        int speed; int delay; boolean released; final List<String> hits = new ArrayList<>();
        Shot(String name, int x, int speed) { super(name, x); this.speed = speed; delay = 2; }
        void tick(Arena arena) {
            if (delay > 0) { delay--; return; }
            released = true;
            x += speed;
            if (target != null && x >= target.x) {
                hits.add(target.name);
                if (target instanceof Unit unit) { unit.hurt(3, this, arena); }
                target = null;
                speed = 0;
            }
        }
        boolean alive() { return speed > 0; }
    }
    static class Unit extends Entity {
        int health; int reload; int shots;
        Unit(String name, int x, int health) { super(name, x); this.health = health; }
        void hurt(int by, Entity from, Arena arena) {
            health -= by;
            arena.log.add(name + " hurt by " + from.name + ", " + health + " left");
        }
        void tick(Arena arena) {
            if (reload > 0) { reload--; return; }
            if (target == null) { target = arena.other(this); }
            if (target != null) {
                shots++;
                Shot shot = new Shot(name + shots, x, 4);
                shot.target = target;
                arena.entities.add(shot);
                reload = 3;
            }
        }
        boolean alive() { return health > 0; }
    }
    static class Wall extends Entity {
        int cracks;
        Wall(String name, int x) { super(name, x); }
        void tick(Arena arena) { if (++cracks % 3 == 0) { arena.log.add(name + " cracks " + cracks); } }
    }
    static class Arena {
        final List<Entity> entities = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        Unit other(Entity than) {
            for (Entity e : entities) { if (e != than && e instanceof Unit unit && unit.alive()) { return unit; } }
            return null;
        }
        void tick() {
            for (Entity e : new ArrayList<>(entities)) { e.tick(this); }
            entities.removeIf(e -> !e.alive());
        }
    }
    public static void main(String[] args) {
        Arena arena = new Arena();
        arena.entities.add(new Unit("knight", 0, 7));
        arena.entities.add(new Unit("archer", 9, 5));
        arena.entities.add(new Wall("wall", 5));
        for (int i = 0; i < 20; i++) {
            arena.tick();
            StringBuilder line = new StringBuilder();
            for (Entity e : arena.entities) {
                line.append(e.name).append('@').append(e.x);
                if (e instanceof Shot shot && shot.released) { line.append('!').append(shot.hits.size()); }
                line.append(' ');
            }
            System.out.println(line.toString().trim());
        }
        arena.log.forEach(System.out::println);
    }
}
