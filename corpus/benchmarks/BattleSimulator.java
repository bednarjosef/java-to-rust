import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Random;

/**
 * Plays many battles between two computer players and prints what happened in them.
 *
 * Each player gains energy over time and spends it on cards. A card puts a unit or a building
 * into the arena. Units walk to the nearest enemy, fight it, and win by bringing down the
 * enemy's keep.
 */
public class BattleSimulator {
    private static final int DEFAULT_BATTLES = 500;

    public static void main(String[] args) {
        int battles = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_BATTLES;
        Statistics statistics = new Statistics();
        for (int i = 0; i < battles; i++) {
            Battle battle = new Battle(1000L + i);
            battle.run();
            statistics.record(battle);
            if (i < 3) {
                battle.printSummary(i);
            }
        }
        statistics.print();
    }
}

enum Side {
    BLUE, RED;

    Side opponent() {
        return this == BLUE ? RED : BLUE;
    }

    /** The direction in which this side's units walk up the arena. */
    int forward() {
        return this == BLUE ? 1 : -1;
    }
}

enum EventType {
    CARD_PLAYED, SPAWNED, HIT, HEALED, EXPIRED, DIED, FINISHED
}

record BattleEvent(int tick, EventType type, int entityId, int amount) {
}

/** Something that stands in the arena, belongs to a side and can be destroyed. */
abstract class Entity {
    protected final int id;
    protected final String name;
    protected final Side side;
    protected final int maxHealth;
    protected final double radius;
    protected double x;
    protected double y;
    protected int health;
    protected final List<StatusEffect> effects = new ArrayList<>();

    protected Entity(int id, String name, Side side, double x, double y, int maxHealth, double radius) {
        this.id = id;
        this.name = name;
        this.side = side;
        this.x = x;
        this.y = y;
        this.maxHealth = maxHealth;
        this.health = maxHealth;
        this.radius = radius;
    }

    abstract void tick(Battle battle);

    abstract boolean isBuilding();

    int getId() {
        return id;
    }

    String getName() {
        return name;
    }

    Side getSide() {
        return side;
    }

    int getHealth() {
        return health;
    }

    boolean isAlive() {
        return health > 0;
    }

    double distanceTo(Entity other) {
        double dx = other.x - x;
        double dy = other.y - y;
        return Math.sqrt(dx * dx + dy * dy) - radius - other.radius;
    }

    void takeDamage(Battle battle, int amount) {
        if (!isAlive()) {
            return;
        }
        int dealt = amount;
        for (StatusEffect effect : effects) {
            dealt = effect.reduceDamage(dealt);
        }
        dealt = Math.min(dealt, health);
        health -= dealt;
        battle.log(EventType.HIT, id, dealt);
        if (health == 0) {
            onDeath(battle);
        }
    }

    void heal(Battle battle, int amount) {
        int healed = Math.min(amount, maxHealth - health);
        if (healed > 0 && isAlive()) {
            health += healed;
            battle.log(EventType.HEALED, id, healed);
        }
    }

    void addEffect(StatusEffect effect) {
        for (StatusEffect existing : effects) {
            if (existing.getName().equals(effect.getName())) {
                existing.extend(effect.getRemainingTicks());
                return;
            }
        }
        effects.add(effect);
    }

    void updateEffects(Battle battle) {
        Iterator<StatusEffect> iterator = effects.iterator();
        while (iterator.hasNext()) {
            StatusEffect effect = iterator.next();
            effect.tick(battle, this);
            if (effect.isOver()) {
                iterator.remove();
            }
        }
    }

    double speedFactor() {
        double factor = 1.0;
        for (StatusEffect effect : effects) {
            factor *= effect.speedFactor();
        }
        return factor;
    }

    protected void onDeath(Battle battle) {
        battle.log(EventType.DIED, id, 0);
        battle.countLoss(name);
    }

    @Override
    public String toString() {
        return String.format("%s#%d(%s, %d/%d)", name, id, side, health, maxHealth);
    }
}

/** Something that acts on an entity for a number of ticks. */
abstract class StatusEffect {
    private final String name;
    private int remainingTicks;

    protected StatusEffect(String name, int ticks) {
        this.name = name;
        this.remainingTicks = ticks;
    }

    String getName() {
        return name;
    }

    int getRemainingTicks() {
        return remainingTicks;
    }

    void extend(int ticks) {
        remainingTicks = Math.max(remainingTicks, ticks);
    }

    boolean isOver() {
        return remainingTicks <= 0;
    }

    void tick(Battle battle, Entity entity) {
        remainingTicks--;
        apply(battle, entity);
    }

    protected void apply(Battle battle, Entity entity) {
    }

    double speedFactor() {
        return 1.0;
    }

    int reduceDamage(int amount) {
        return amount;
    }
}

class SlowEffect extends StatusEffect {
    private final double factor;

    SlowEffect(double factor, int ticks) {
        super("slow", ticks);
        this.factor = factor;
    }

    @Override
    double speedFactor() {
        return factor;
    }
}

class PoisonEffect extends StatusEffect {
    private static final int INTERVAL = 10;
    private final int damage;

    PoisonEffect(int damage, int ticks) {
        super("poison", ticks);
        this.damage = damage;
    }

    @Override
    protected void apply(Battle battle, Entity entity) {
        if (getRemainingTicks() % INTERVAL == 0) {
            entity.takeDamage(battle, damage);
        }
    }
}

class ArmorEffect extends StatusEffect {
    private final int percent;

    ArmorEffect(int percent, int ticks) {
        super("armor", ticks);
        this.percent = percent;
    }

    @Override
    int reduceDamage(int amount) {
        return amount - amount * percent / 100;
    }
}

/** An entity that walks and attacks. */
abstract class Unit extends Entity {
    protected final double speed;
    protected final int damage;
    protected final double range;
    protected final int attackInterval;
    protected int cooldown;
    protected Entity target;

    protected Unit(int id, String name, Side side, double x, double y, int health, double radius,
                   double speed, int damage, double range, int attackInterval) {
        super(id, name, side, x, y, health, radius);
        this.speed = speed;
        this.damage = damage;
        this.range = range;
        this.attackInterval = attackInterval;
        this.cooldown = attackInterval / 2;
    }

    @Override
    boolean isBuilding() {
        return false;
    }

    protected boolean canTarget(Entity other) {
        return other.isAlive() && other.getSide() != side;
    }

    protected Entity findTarget(Battle battle) {
        Entity best = null;
        double bestDistance = Double.MAX_VALUE;
        for (Entity other : battle.getEntities()) {
            if (!canTarget(other)) {
                continue;
            }
            double distance = distanceTo(other);
            if (distance < bestDistance) {
                best = other;
                bestDistance = distance;
            }
        }
        return best;
    }

    @Override
    void tick(Battle battle) {
        if (cooldown > 0) {
            cooldown--;
        }
        if (target == null || !target.isAlive() || battle.getTick() % 8 == id % 8) {
            target = findTarget(battle);
        }
        if (target == null) {
            return;
        }
        if (distanceTo(target) <= range) {
            if (cooldown == 0) {
                attack(battle, target);
                cooldown = attackInterval;
            }
        } else {
            moveTowards(target);
        }
    }

    protected void moveTowards(Entity goal) {
        double dx = goal.x - x;
        double dy = goal.y - y;
        double length = Math.sqrt(dx * dx + dy * dy);
        double step = speed * speedFactor();
        if (length > step) {
            x += dx / length * step;
            y += dy / length * step;
        }
    }

    protected abstract void attack(Battle battle, Entity enemy);
}

class Knight extends Unit {
    Knight(int id, Side side, double x, double y) {
        super(id, "Knight", side, x, y, 1400, 0.5, 0.05, 160, 1.2, 12);
        addEffect(new ArmorEffect(30, 100));
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        enemy.takeDamage(battle, damage);
    }
}

class Skeleton extends Unit {
    Skeleton(int id, Side side, double x, double y) {
        super(id, "Skeleton", side, x, y, 80, 0.3, 0.09, 80, 0.5, 10);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        enemy.takeDamage(battle, damage);
    }
}

class Archer extends Unit {
    Archer(int id, Side side, double x, double y) {
        super(id, "Archer", side, x, y, 300, 0.4, 0.06, 110, 5.0, 11);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        battle.launch(new Arrow(this, enemy, damage));
    }
}

class Giant extends Unit {
    Giant(int id, Side side, double x, double y) {
        super(id, "Giant", side, x, y, 4000, 0.9, 0.03, 250, 1.2, 15);
    }

    /** Giants walk past units and only care for buildings. */
    @Override
    protected boolean canTarget(Entity other) {
        return other.isBuilding() && super.canTarget(other);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        enemy.takeDamage(battle, damage);
    }
}

class IceMage extends Unit {
    IceMage(int id, Side side, double x, double y) {
        super(id, "IceMage", side, x, y, 700, 0.5, 0.05, 75, 5.5, 17);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        battle.launch(new FrostBolt(this, enemy, damage));
    }
}

class Bomber extends Unit {
    Bomber(int id, Side side, double x, double y) {
        super(id, "Bomber", side, x, y, 330, 0.4, 0.06, 220, 4.5, 18);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        battle.launch(new Bomb(this, enemy, damage));
    }
}

class Healer extends Unit {
    private static final int HEAL_INTERVAL = 25;
    private static final double HEAL_RADIUS = 4.0;
    private int nextHeal = HEAL_INTERVAL;

    Healer(int id, Side side, double x, double y) {
        super(id, "Healer", side, x, y, 900, 0.5, 0.05, 90, 1.5, 15);
    }

    @Override
    void tick(Battle battle) {
        nextHeal--;
        if (nextHeal == 0) {
            nextHeal = HEAL_INTERVAL;
            for (Entity friend : battle.entitiesNear(x, y, HEAL_RADIUS, side)) {
                if (!friend.isBuilding()) {
                    friend.heal(battle, 60);
                }
            }
        }
        super.tick(battle);
    }

    @Override
    protected void attack(Battle battle, Entity enemy) {
        enemy.takeDamage(battle, damage);
        enemy.addEffect(new PoisonEffect(12, 60));
    }
}

/** An entity that stays where it was built. */
abstract class Building extends Entity {
    protected Building(int id, String name, Side side, double x, double y, int health, double radius) {
        super(id, name, side, x, y, health, radius);
    }

    @Override
    boolean isBuilding() {
        return true;
    }
}

class Tower extends Building {
    private final double range;
    private final int damage;
    private final int attackInterval;
    private int cooldown;
    private Entity target;

    Tower(int id, String name, Side side, double x, double y, int health, int damage, double range) {
        super(id, name, side, x, y, health, 1.5);
        this.damage = damage;
        this.range = range;
        this.attackInterval = 9;
    }

    @Override
    void tick(Battle battle) {
        if (cooldown > 0) {
            cooldown--;
            return;
        }
        if (target == null || !target.isAlive() || distanceTo(target) > range) {
            target = null;
            double nearest = range;
            for (Entity other : battle.getEntities()) {
                if (other.getSide() == side || !other.isAlive()) {
                    continue;
                }
                double distance = distanceTo(other);
                if (distance <= nearest) {
                    nearest = distance;
                    target = other;
                }
            }
        }
        if (target != null) {
            battle.launch(new Arrow(this, target, damage));
            cooldown = attackInterval;
        }
    }
}

class Keep extends Tower {
    Keep(int id, Side side, double x, double y) {
        super(id, "Keep", side, x, y, 4800, 110, 7.0);
    }

    @Override
    protected void onDeath(Battle battle) {
        super.onDeath(battle);
        battle.finish(side.opponent());
    }
}

class Tombstone extends Building {
    private static final int SPAWN_INTERVAL = 40;
    private int age;

    Tombstone(int id, Side side, double x, double y) {
        super(id, "Tombstone", side, x, y, 550, 0.8);
    }

    @Override
    void tick(Battle battle) {
        age++;
        if (age % SPAWN_INTERVAL == 0) {
            battle.spawn("Skeleton", side, x - 0.5, y + side.forward());
            battle.spawn("Skeleton", side, x + 0.5, y + side.forward());
        }
        health = Math.max(0, health - 1);
        if (health == 0) {
            battle.log(EventType.EXPIRED, id, age);
            onDeath(battle);
        }
    }
}

/** Something in flight that follows its target until it reaches it. */
abstract class Projectile {
    protected final Side side;
    protected final Entity target;
    protected final int damage;
    private final double speed;
    private double x;
    private double y;
    private boolean done;

    protected Projectile(Entity shooter, Entity target, int damage, double speed) {
        this.side = shooter.getSide();
        this.target = target;
        this.damage = damage;
        this.speed = speed;
        this.x = shooter.x;
        this.y = shooter.y;
    }

    boolean isDone() {
        return done;
    }

    void tick(Battle battle) {
        double dx = target.x - x;
        double dy = target.y - y;
        double distance = Math.sqrt(dx * dx + dy * dy);
        if (distance <= speed) {
            x = target.x;
            y = target.y;
            done = true;
            impact(battle);
        } else {
            x += dx / distance * speed;
            y += dy / distance * speed;
        }
    }

    protected abstract void impact(Battle battle);
}

class Arrow extends Projectile {
    Arrow(Entity shooter, Entity target, int damage) {
        super(shooter, target, damage, 0.6);
    }

    @Override
    protected void impact(Battle battle) {
        target.takeDamage(battle, damage);
    }
}

class FrostBolt extends Projectile {
    FrostBolt(Entity shooter, Entity target, int damage) {
        super(shooter, target, damage, 0.5);
    }

    @Override
    protected void impact(Battle battle) {
        target.takeDamage(battle, damage);
        if (target.isAlive()) {
            target.addEffect(new SlowEffect(0.65, 30));
        }
    }
}

class Bomb extends Projectile {
    private static final double BLAST_RADIUS = 1.5;

    Bomb(Entity shooter, Entity target, int damage) {
        super(shooter, target, damage, 0.35);
    }

    @Override
    protected void impact(Battle battle) {
        for (Entity victim : battle.entitiesNear(target.x, target.y, BLAST_RADIUS, side.opponent())) {
            victim.takeDamage(battle, damage);
        }
    }
}

record Card(String name, int cost, int count) {
}

class Player {
    private static final int MAX_ENERGY = 100;
    private final Side side;
    private final List<Card> deck = new ArrayList<>();
    private int energy = 50;
    private int cardsPlayed;

    Player(Side side, Random random) {
        this.side = side;
        deck.add(new Card("Knight", 30, 1));
        deck.add(new Card("Archer", 30, 2));
        deck.add(new Card("Giant", 50, 1));
        deck.add(new Card("IceMage", 40, 1));
        deck.add(new Card("Bomber", 20, 1));
        deck.add(new Card("Healer", 40, 1));
        deck.add(new Card("Tombstone", 30, 1));
        deck.add(new Card("Skeleton", 10, 3));
        Collections.shuffle(deck, random);
    }

    int getCardsPlayed() {
        return cardsPlayed;
    }

    void tick(Battle battle, Random random) {
        if (battle.getTick() % 2 == 0 && energy < MAX_ENERGY) {
            energy++;
        }
        Card card = deck.get(0);
        if (energy < card.cost() || random.nextInt(20) != 0) {
            return;
        }
        energy -= card.cost();
        cardsPlayed++;
        deck.remove(0);
        deck.add(card);
        double x = 2.0 + random.nextDouble() * (Battle.WIDTH - 4.0);
        double y = side == Side.BLUE ? 8.0 + random.nextInt(6) : Battle.HEIGHT - 8.0 - random.nextInt(6);
        battle.log(EventType.CARD_PLAYED, 0, card.cost());
        for (int i = 0; i < card.count(); i++) {
            battle.spawn(card.name(), side, x + i * 0.6, y);
        }
    }
}

class Battle {
    static final double WIDTH = 18.0;
    static final double HEIGHT = 32.0;
    private static final int MAX_TICKS = 3600;

    private final Random random;
    private final List<Entity> entities = new ArrayList<>();
    private final List<Entity> arriving = new ArrayList<>();
    private final List<Projectile> projectiles = new ArrayList<>();
    private final Map<Integer, Entity> entitiesById = new HashMap<>();
    private final Map<String, Integer> losses = new HashMap<>();
    private final List<BattleEvent> events = new ArrayList<>();
    private final List<Player> players = new ArrayList<>();
    private int nextId = 1;
    private int tick;
    private Side winner;
    private boolean finished;

    Battle(long seed) {
        random = new Random(seed);
        for (Side side : Side.values()) {
            players.add(new Player(side, random));
            double back = side == Side.BLUE ? 2.5 : HEIGHT - 2.5;
            add(new Keep(nextId++, side, WIDTH / 2, back));
            double front = back + 4.0 * side.forward();
            add(new Tower(nextId++, "Tower", side, 3.5, front, 3000, 90, 7.5));
            add(new Tower(nextId++, "Tower", side, WIDTH - 3.5, front, 3000, 90, 7.5));
        }
    }

    int getTick() {
        return tick;
    }

    List<Entity> getEntities() {
        return entities;
    }

    List<BattleEvent> getEvents() {
        return events;
    }

    Map<String, Integer> getLosses() {
        return losses;
    }

    Side getWinner() {
        return winner;
    }

    Entity find(int id) {
        return entitiesById.get(id);
    }

    void log(EventType type, int entityId, int amount) {
        events.add(new BattleEvent(tick, type, entityId, amount));
    }

    void countLoss(String name) {
        losses.merge(name, 1, Integer::sum);
    }

    void launch(Projectile projectile) {
        projectiles.add(projectile);
    }

    void finish(Side side) {
        if (!finished) {
            finished = true;
            winner = side;
            log(EventType.FINISHED, 0, tick);
        }
    }

    void spawn(String name, Side side, double x, double y) {
        int id = nextId++;
        Entity entity = switch (name) {
            case "Knight" -> new Knight(id, side, x, y);
            case "Archer" -> new Archer(id, side, x, y);
            case "Giant" -> new Giant(id, side, x, y);
            case "IceMage" -> new IceMage(id, side, x, y);
            case "Bomber" -> new Bomber(id, side, x, y);
            case "Healer" -> new Healer(id, side, x, y);
            case "Skeleton" -> new Skeleton(id, side, x, y);
            case "Tombstone" -> new Tombstone(id, side, x, y);
            default -> throw new IllegalArgumentException("Unknown card: " + name);
        };
        arriving.add(entity);
        log(EventType.SPAWNED, id, entity.getHealth());
    }

    private void add(Entity entity) {
        entities.add(entity);
        entitiesById.put(entity.getId(), entity);
    }

    List<Entity> entitiesNear(double x, double y, double radius, Side side) {
        List<Entity> found = new ArrayList<>();
        for (Entity entity : entities) {
            if (entity.getSide() == side && entity.isAlive()) {
                double dx = entity.x - x;
                double dy = entity.y - y;
                if (dx * dx + dy * dy <= radius * radius) {
                    found.add(entity);
                }
            }
        }
        return found;
    }

    void run() {
        while (!finished && tick < MAX_TICKS) {
            step();
            tick++;
        }
        if (!finished) {
            finish(sideWithMoreHealth());
        }
    }

    private void step() {
        for (Player player : players) {
            player.tick(this, random);
        }
        for (Entity entity : arriving) {
            add(entity);
        }
        arriving.clear();
        for (Entity entity : entities) {
            entity.updateEffects(this);
            if (entity.isAlive()) {
                entity.tick(this);
            }
        }
        for (Projectile projectile : projectiles) {
            projectile.tick(this);
        }
        projectiles.removeIf(Projectile::isDone);
        entities.removeIf(entity -> !entity.isAlive());
    }

    private Side sideWithMoreHealth() {
        int blue = 0;
        int red = 0;
        for (Entity entity : entities) {
            if (entity.isBuilding()) {
                if (entity.getSide() == Side.BLUE) {
                    blue += entity.getHealth();
                } else {
                    red += entity.getHealth();
                }
            }
        }
        return blue >= red ? Side.BLUE : Side.RED;
    }

    void printSummary(int number) {
        System.out.println("Battle " + number + ": " + winner + " wins after " + tick + " ticks, "
                + events.size() + " events, " + entitiesById.size() + " entities");
        for (Player player : players) {
            System.out.println("  cards played: " + player.getCardsPlayed());
        }
        for (Entity entity : entities) {
            System.out.println("  standing: " + entity);
        }
        BattleEvent biggest = null;
        for (BattleEvent event : events) {
            if (event.type() == EventType.HIT && (biggest == null || event.amount() > biggest.amount())) {
                biggest = event;
            }
        }
        if (biggest != null) {
            Entity victim = find(biggest.entityId());
            System.out.println("  biggest hit: " + biggest.amount() + " on " + victim.getName()
                    + " at tick " + biggest.tick());
        }
    }
}

/** What happened over all battles. */
class Statistics {
    private final Map<Side, Integer> wins = new HashMap<>();
    private final Map<String, Integer> losses = new HashMap<>();
    private long ticks;
    private long events;
    private long damage;
    private long checksum = 17;

    void record(Battle battle) {
        wins.merge(battle.getWinner(), 1, Integer::sum);
        for (Map.Entry<String, Integer> entry : battle.getLosses().entrySet()) {
            losses.merge(entry.getKey(), entry.getValue(), Integer::sum);
        }
        ticks += battle.getTick();
        events += battle.getEvents().size();
        for (BattleEvent event : battle.getEvents()) {
            if (event.type() == EventType.HIT) {
                damage += event.amount();
            }
            checksum = checksum * 31 + event.tick();
            checksum = checksum * 31 + event.type().ordinal();
            checksum = checksum * 31 + event.entityId();
            checksum = checksum * 31 + event.amount();
        }
    }

    void print() {
        System.out.println("Wins: blue " + wins.getOrDefault(Side.BLUE, 0) + ", red " + wins.getOrDefault(Side.RED, 0));
        System.out.println("Ticks: " + ticks);
        System.out.println("Events: " + events);
        System.out.println("Damage: " + damage);
        List<String> names = new ArrayList<>(losses.keySet());
        Collections.sort(names);
        for (String name : names) {
            System.out.printf("%-10s lost %7d%n", name, losses.get(name));
        }
        System.out.println("Checksum: " + Long.toHexString(checksum));
    }
}
