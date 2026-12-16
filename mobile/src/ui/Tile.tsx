import './RecipeCard.css';

const COLOURS = ['tile', 'tile tile--lime', 'tile tile--lilac', 'tile tile--sunken'];

/**
 * What keeps the place of a picture a recipe or a dish does not have: a
 * colour drawn from `id`, the same every time, and a shape of the ground
 * over it. It says nothing.
 */
export function Tile({ id }: { id: string }) {
  let seed = 0;
  for (let at = 0; at < id.length; at += 1) seed += id.charCodeAt(at);
  return (
    <view className={COLOURS[seed % COLOURS.length]} accessibility-element={false}>
      <view className="blob blob--ground tile__shape" />
    </view>
  );
}
