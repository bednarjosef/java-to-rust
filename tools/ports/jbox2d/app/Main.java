package app;

import org.jbox2d.collision.shapes.CircleShape;
import org.jbox2d.collision.shapes.PolygonShape;
import org.jbox2d.common.Vec2;
import org.jbox2d.dynamics.Body;
import org.jbox2d.dynamics.BodyDef;
import org.jbox2d.dynamics.BodyType;
import org.jbox2d.dynamics.FixtureDef;
import org.jbox2d.dynamics.World;

/** Lets a stack of boxes and a ball fall to the ground. */
public class Main {
    private static Body box(World world, float x, float y, float half) {
        BodyDef def = new BodyDef();
        def.type = BodyType.DYNAMIC;
        def.position.set(x, y);
        Body body = world.createBody(def);
        PolygonShape shape = new PolygonShape();
        shape.setAsBox(half, half);
        FixtureDef fixture = new FixtureDef();
        fixture.shape = shape;
        fixture.density = 1f;
        fixture.friction = 0.3f;
        body.createFixture(fixture);
        return body;
    }

    public static void main(String[] args) {
        World world = new World(new Vec2(0, -10));
        BodyDef ground = new BodyDef();
        ground.position.set(0, -10);
        PolygonShape floor = new PolygonShape();
        floor.setAsBox(50, 10);
        world.createBody(ground).createFixture(floor, 0);
        Body[] stack = new Body[4];
        for (int i = 0; i < stack.length; i++) {
            stack[i] = box(world, 0.1f * i, 1 + 2.5f * i, 0.5f);
        }
        BodyDef ballDef = new BodyDef();
        ballDef.type = BodyType.DYNAMIC;
        ballDef.position.set(-8, 4);
        Body ball = world.createBody(ballDef);
        CircleShape circle = new CircleShape();
        circle.setRadius(0.7f);
        FixtureDef round = new FixtureDef();
        round.shape = circle;
        round.density = 3;
        round.restitution = 0.4f;
        ball.createFixture(round);
        ball.setLinearVelocity(new Vec2(9, 2));
        for (int step = 1; step <= 180; step++) {
            world.step(1 / 60f, 8, 3);
            if (step % 30 == 0) {
                StringBuilder line = new StringBuilder().append(step);
                for (Body b : stack) {
                    line.append(String.format("  %.2f %.2f %.2f", b.getPosition().x, b.getPosition().y, b.getAngle()));
                }
                line.append(String.format("  ball %.2f %.2f", ball.getPosition().x, ball.getPosition().y));
                System.out.println(line + "  " + world.getContactCount());
            }
        }
        System.out.println(world.getBodyCount() + " " + ball.isAwake());
    }
}
