<?php
declare(strict_types=1);
require_once __DIR__ . '/RMojo.php';
if (RMojo::call("def add(a, b):\n    return a + b\n", 'add', 10, 32) !== 42) throw new Exception('add');
if (RMojo::call("def answer():\n    return 42\n", 'answer') !== 42) throw new Exception('answer');
$f = RMojo::loadFile(__DIR__.'/../examples/math.rmojo', 'total', 1);
if ($f(10) !== 45 || $f(1000000) !== 499999500000) throw new Exception('total');
try { $f(1.25); throw new Exception('accepted float'); } catch (InvalidArgumentException $e) {}
$f->close();
try { $f(1); throw new Exception('closed'); } catch (LogicException $e) {}
echo "PHP native calls passed\n";
