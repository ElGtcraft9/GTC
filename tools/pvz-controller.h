#pragma once

#include <SDL2/SDL.h>
#include <algorithm>
#include <array>
#include <cmath>
#include "LawnApp.h"
#include "Lawn/Board.h"
#include "Lawn/Coin.h"
#include "Lawn/CursorObject.h"
#include "Lawn/Cutscene.h"
#include "Lawn/SeedPacket.h"
#include "SexyAppFramework/WidgetManager.h"

namespace GtcPvz
{
class Controller
{
public:
    void Start()
    {
        if (SDL_InitSubSystem(SDL_INIT_GAMECONTROLLER) == 0)
            Find();
        mLastUpdate = SDL_GetTicks();
    }

    void Stop()
    {
        if (mPad)
        {
            SDL_GameControllerClose(mPad);
        }
        mPad = nullptr;
        ShowMouse();
    }

    void Event(const SDL_Event& event)
    {
        if (event.type == SDL_CONTROLLERDEVICEADDED)
            Find();
        else if (event.type == SDL_CONTROLLERDEVICEREMOVED && mPad &&
                 event.cdevice.which == SDL_JoystickInstanceID(SDL_GameControllerGetJoystick(mPad)))
        {
            Reconnect();
        }
        else if (event.type == SDL_MOUSEMOTION || event.type == SDL_MOUSEBUTTONDOWN)
            ShowMouse();
    }

    void Update(LawnApp& app)
    {
        const Uint32 now = SDL_GetTicks();
        const float elapsed = std::min(now - mLastUpdate, Uint32(50)) / 1000.0f;
        mLastUpdate = now;
        if (!mPad)
            return;
        if (!SDL_GameControllerGetAttached(mPad))
        {
            Reconnect();
            return;
        }

        auto button = [this](SDL_GameControllerButton key) {
            return SDL_GameControllerGetButton(mPad, key) != 0;
        };
        const float x = Axis(SDL_CONTROLLER_AXIS_LEFTX) + button(SDL_CONTROLLER_BUTTON_DPAD_RIGHT)
            - button(SDL_CONTROLLER_BUTTON_DPAD_LEFT);
        const float y = Axis(SDL_CONTROLLER_AXIS_LEFTY) + button(SDL_CONTROLLER_BUTTON_DPAD_DOWN)
            - button(SDL_CONTROLLER_BUTTON_DPAD_UP);
        const std::array<bool, 8> current = {
            button(SDL_CONTROLLER_BUTTON_A), button(SDL_CONTROLLER_BUTTON_B),
            button(SDL_CONTROLLER_BUTTON_X), button(SDL_CONTROLLER_BUTTON_Y),
            button(SDL_CONTROLLER_BUTTON_LEFTSHOULDER), button(SDL_CONTROLLER_BUTTON_RIGHTSHOULDER),
            Axis(SDL_CONTROLLER_AXIS_TRIGGERLEFT) > 0.35f, Axis(SDL_CONTROLLER_AXIS_TRIGGERRIGHT) > 0.35f,
        };
        std::array<bool, 8> pressed{};
        for (size_t i = 0; i < current.size(); ++i)
            pressed[i] = current[i] && !mPrevious[i];
        mPrevious = current;

        if (!app.mActive || app.mMinimized || !app.mWidgetManager)
            return;
        if (x == 0 && y == 0 && std::none_of(pressed.begin(), pressed.end(), [](bool down) { return down; }))
            return;

        auto& widgets = *app.mWidgetManager;
        if (!mOwnsCursor)
        {
            mX = static_cast<float>(widgets.mLastMouseX);
            mY = static_cast<float>(widgets.mLastMouseY);
            SDL_ShowCursor(SDL_DISABLE);
            mOwnsCursor = true;
        }
        const float speed = 420.0f * elapsed / std::max(1.0f, std::hypot(x, y));
        mX = std::clamp(mX + x * speed, 0.0f, static_cast<float>(app.mWidth - 1));
        mY = std::clamp(mY + y * speed, 0.0f, static_cast<float>(app.mHeight - 1));
        const int mouseX = static_cast<int>(mX);
        const int mouseY = static_cast<int>(mY);
        widgets.MouseMove(mouseX, mouseY);
        widgets.MarkAllDirty();

        if (pressed[0])
        {
            widgets.MouseDown(mouseX, mouseY, 1);
            widgets.MouseUp(mouseX, mouseY, 1);
        }

        Board* board = app.mBoard;
        const bool dialog = app.GetDialogCount() != 0;
        const bool playing = board && app.mGameScene == GameScenes::SCENE_PLAYING;
        const bool usingBoard = board && !dialog && !board->mPaused && board->mTimeStopCounter == 0
            && (playing || board->mCutScene->IsInShovelTutorial());
        if (pressed[3] && !dialog)
        {
            if (usingBoard)
            {
                if (board->mCursorObject->mCursorType != CursorType::CURSOR_TYPE_NORMAL)
                    board->RefreshSeedPacketFromCursor();
                if (board->CanInteractWithBoardButtons())
                    app.DoNewOptions(false);
            }
            else if (app.mGameSelector && !board)
                app.DoNewOptions(true);
            return;
        }
        if (pressed[1] || pressed[3])
        {
            if (usingBoard)
            {
                if (board->mCursorObject->mCursorType != CursorType::CURSOR_TYPE_NORMAL)
                    board->RefreshSeedPacketFromCursor();
            }
            else
                Key(widgets, Sexy::KEYCODE_ESCAPE);
            return;
        }
        if (!usingBoard)
            return;
        if (pressed[2] && board->mShowShovel)
        {
            const bool holdingShovel = board->mCursorObject->mCursorType == CursorType::CURSOR_TYPE_SHOVEL;
            if (board->mCursorObject->mCursorType != CursorType::CURSOR_TYPE_NORMAL)
                board->RefreshSeedPacketFromCursor();
            if (!holdingShovel)
                board->PickUpTool(GameObjectType::OBJECT_TYPE_SHOVEL);
        }
        if (!playing)
            return;
        if (pressed[4] != pressed[5])
            SelectSeed(*board, pressed[4] ? -1 : 1);
        if (pressed[6] || pressed[7])
        {
            Coin* coin = nullptr;
            while (board->IterateCoins(coin))
                if (coin->IsSun() && !coin->mIsBeingCollected &&
                    coin->mPosX + coin->mWidth > 0 && coin->mPosX < app.mWidth &&
                    coin->mPosY + coin->mHeight > 0 && coin->mPosY < app.mHeight)
                    coin->MouseDown(mouseX, mouseY, 1);
        }
    }

    void Draw(SDL_Renderer* renderer) const
    {
        if (!mOwnsCursor || !mPad)
            return;
        const int x = static_cast<int>(mX);
        const int y = static_cast<int>(mY);
        SDL_RenderSetClipRect(renderer, nullptr);
        SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
        SDL_RenderDrawLine(renderer, x, y, x, y + 15);
        SDL_RenderDrawLine(renderer, x, y, x + 11, y + 11);
        SDL_RenderDrawLine(renderer, x, y + 15, x + 11, y + 11);
        SDL_SetRenderDrawColor(renderer, 255, 255, 255, 255);
        for (int row = 2; row <= 12; ++row)
            SDL_RenderDrawLine(renderer, x + 1, y + row, x + std::min(row - 1, 27 - row * 2), y + row);
    }

private:
    SDL_GameController* mPad = nullptr;
    std::array<bool, 8> mPrevious{};
    Uint32 mLastUpdate = 0;
    float mX = 0;
    float mY = 0;
    bool mOwnsCursor = false;

    void Find()
    {
        if (mPad)
            return;
        for (int i = 0; i < SDL_NumJoysticks(); ++i)
        {
            if (SDL_IsGameController(i) && (mPad = SDL_GameControllerOpen(i)))
            {
                // A button held while connecting is not a new press.
                mPrevious.fill(true);
                SDL_Log("PvZ: mando conectado (%s)", SDL_GameControllerName(mPad));
                return;
            }
        }
    }

    void ShowMouse()
    {
        if (mOwnsCursor)
        {
            mOwnsCursor = false;
            SDL_ShowCursor(SDL_ENABLE);
        }
    }

    void Reconnect()
    {
        Stop();
        Find();
        if (!mPad)
            SDL_Log("PvZ: modo PC (sin mando)");
    }

    float Axis(SDL_GameControllerAxis axis) const
    {
        const float value = SDL_GameControllerGetAxis(mPad, axis) / 32768.0f;
        const float magnitude = std::max(0.0f, std::abs(value) - 0.2f) / 0.8f;
        return std::copysign(magnitude, value);
    }

    static void Key(Sexy::WidgetManager& widgets, Sexy::KeyCode key)
    {
        widgets.KeyDown(key);
        widgets.KeyUp(key);
    }

    static void SelectSeed(Board& board, int direction)
    {
        if (!board.mSeedBank || !board.mCursorObject || !board.mSeedBank->mNumPackets)
            return;
        const int count = board.mSeedBank->mNumPackets;
        const bool holding = board.mCursorObject->mCursorType == CursorType::CURSOR_TYPE_PLANT_FROM_BANK;
        const int start = holding ? board.mCursorObject->mSeedBankIndex : (direction > 0 ? -1 : 0);
        for (int step = 1; step <= count; ++step)
        {
            const int slot = (start + count + step * direction) % count;
            auto& packet = board.mSeedBank->mSeedPackets[slot];
            if (!packet.CanPickUp())
                continue;
            if (board.mCursorObject->mCursorType != CursorType::CURSOR_TYPE_NORMAL)
                board.RefreshSeedPacketFromCursor();
            packet.MouseDown(packet.mX, packet.mY, 1);
            return;
        }
    }
};

inline Controller Pad;
}
